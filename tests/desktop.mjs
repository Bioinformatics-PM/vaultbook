// Drives the real program on Windows: its web view is the one of the system, and only there can a
// PDF be written without a window that asks where.
//
//   node tests/desktop.mjs target/release/vaultbook.exe screenshots

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright";

const [program, pictures] = process.argv.slice(2);
const PORT = 9222;
const folder = mkdtempSync(join(tmpdir(), "vaultbook-"));
const file = join(folder, "saved.pdf");
mkdirSync(pictures, { recursive: true });

const app = spawn(program, {
  stdio: "inherit",
  env: { ...process.env, VAULTBOOK_PDF: file, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` },
});
app.on("exit", (code) => code && process.exit(code));

async function connect() {
  for (let i = 0; i < 60; i++) {
    try {
      const browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
      const page = browser.contexts()[0]?.pages()[0];
      if (page) return page;
      await browser.close();
    } catch {
      // The window is not there yet.
    }
    await new Promise((resolve) => setTimeout(resolve, 1000));
  }
  throw new Error("the window did not open");
}

const pagesIn = (pdf) => readFileSync(pdf).toString("latin1").match(/\/Type \/Page\b/g)?.length;
const step = async (name, run) => {
  const start = performance.now();
  await run();
  console.log(`ok - ${name} (${Math.round(performance.now() - start)} ms)`);
};

try {
  const page = await connect();
  page.setDefaultTimeout(60_000);
  const problems = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => message.type() === "error" && problems.push(message.text()));
  const picture = (name) => page.screenshot({ path: join(pictures, `${name}.png`) });

  await step("the dashboard opens", async () => {
    await page.waitForFunction(() => vaultbook.reader && document.querySelector(".board"));
    await picture("dashboard");
  });
  await step("a chapter opens", async () => {
    await page.evaluate(() => vaultbook.openChapter(vaultbook.book.byTitle.get("P-Value")));
    await page.locator(".spread .opener h1", { hasText: "P-Value" }).waitFor();
    await picture("chapter");
  });
  const save = async (name) => {
    await page.click(".sheet button:has-text('Make the PDF'), .sheet button:has-text('Créer le PDF')");
    await page.waitForFunction(() => /ready|prêt|could not|pas pu/.test(document.querySelector(".sheet h2")?.textContent), null, { timeout: 240_000 });
    await picture(name);
    assert.ok(existsSync(file), await page.locator(".sheet").textContent());
    console.log(`     ${pagesIn(file)} pages, ${Math.round(statSync(file).size / 1e4) / 100} MB`);
  };
  await step("a chapter is saved as PDF", async () => {
    await page.click(".top .round:not(.aa)");
    await save("pdf-chapter");
    assert.ok(pagesIn(file) > 8);
    await page.click(".sheet .close");
  });
  await step("a part is saved as PDF", async () => {
    await page.click(".top .round:not(.aa)");
    await page.selectOption(".sheet select", { label: "Scientific Practice" });
    await save("pdf-part");
    assert.ok(pagesIn(file) > 500);
    await page.click(".sheet .close");
  });
  await step("another book is added", async () => {
    const notes = join(folder, "Bread");
    cpSync(join(import.meta.dirname, "vault"), notes, { recursive: true });
    await page.evaluate(async (folder) => {
      const id = await window.__TAURI__.core.invoke("call", { request: { cmd: "add_book", folder } });
      await vaultbook.loadShelf();
      await vaultbook.showBook(id);
    }, notes);
    await page.locator(".plan h1", { hasText: "Bread, the book" }).waitFor();
    await picture("second-book");
  });
  assert.deepEqual(problems, [], "the page reported errors");
} finally {
  app.kill();
}
process.exit(0);
