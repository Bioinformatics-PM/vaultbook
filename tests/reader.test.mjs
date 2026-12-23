// Drives the interface in a browser, over the development server and the sample vault.
//
//   cargo build && npm ci --prefix tests && npm test --prefix tests

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, afterEach, before, beforeEach, test } from "node:test";
import { chromium } from "playwright";

const ROOT = join(import.meta.dirname, "..");
const PORT = 4199;

let browser, server, page, folder, problems;

before(async () => {
  browser = await chromium.launch();
});
after(() => browser?.close());

beforeEach(async () => {
  folder = mkdtempSync(join(tmpdir(), "vaultbook-"));
  const program = join(ROOT, "target/debug/vaultbook-devserver");
  server = spawn(program, [join(ROOT, "tests/vault"), PORT, join(folder, "progress.db")]);
  await new Promise((resolve, reject) => {
    server.stdout.on("data", (text) => String(text).includes("http://") && resolve());
    server.on("error", reject);
    server.on("exit", () => reject(new Error("the development server stopped")));
  });
  problems = [];
  page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => message.type() === "error" && problems.push(message.text()));
  await page.goto(`http://127.0.0.1:${PORT}/`);
  await page.waitForSelector(".plan");
});
afterEach(async () => {
  await page?.close();
  server?.kill();
  rmSync(folder, { recursive: true });
  assert.deepEqual(problems, [], "the page reported errors");
});

// Pages are also laid out in a hidden copy, to be counted: look at the open book only.
const inBook = (selector) => page.locator(`.spread ${selector}`);
const title = () => inBook(".opener h1");
const open = async (name) => {
  await page.keyboard.press("/");
  await page.keyboard.type(name);
  await page.locator(".search ol b", { hasText: name }).first().waitFor();
  await page.keyboard.press("Enter");
  await expectText(title(), name);
};

async function expectText(locator, text) {
  try {
    await locator.filter({ hasText: text }).first().waitFor({ timeout: 4000 });
  } catch {
    assert.fail(`expected "${text}", found ${JSON.stringify(await locator.allTextContents())}`);
  }
}

/** Whether the middle of an element is on the open pages and not hidden. */
const visible = (selector) =>
  inBook(selector).first().evaluate((el) => {
    const box = el.getClientRects()[0];
    const spread = document.querySelector(".spread").getBoundingClientRect();
    const x = box.left + Math.min(box.width, 40) / 2;
    return x > spread.left && x < spread.right && box.top >= spread.top && box.bottom <= spread.bottom;
  });

test("a goal gives a path, read chapter by chapter", async () => {
  await expectText(page.locator(".plan h1"), "Two parts, one book");
  await page.click(".goal-list button:has-text('Bake a loaf')");
  assert.deepEqual(await page.locator(".goal-card .steps b").allTextContents(), ["Flour", "Baker's Percentage", "Fermentation"]);
  await page.click("text=Start this path");
  await expectText(title(), "Flour");
  await inBook("button:has-text('I have learned this')").click();
  await expectText(title(), "Baker's Percentage");
  await expectText(page.locator(".path-head"), "1 of 3 learned");
  for (let i = 0; i < 4 && (await title().textContent()) !== "Fermentation"; i++) {
    await page.keyboard.press("ArrowRight");
    await page.waitForTimeout(150);
  }
  await expectText(title(), "Fermentation");
  await page.keyboard.press("ArrowLeft");
  await expectText(title(), "Baker's Percentage");
});

test("the place, the progress and the settings are kept", async () => {
  await open("Baker's Percentage");
  await page.keyboard.press("End");
  await page.click(".papers button:nth-child(3)");
  await page.click(".steps li.now input");
  const folio = await page.locator(".turn span").textContent();
  await page.waitForTimeout(600);
  await page.reload();
  await expectText(title(), "Baker's Percentage");
  await expectText(page.locator(".turn span"), folio);
  await expectText(page.locator(".path-head"), "1 of 3 learned");
  assert.equal(await page.locator("html").getAttribute("data-theme"), "night");
});

test("search opens the page of the result, at the depth it needs", async () => {
  await page.keyboard.press("Control+k");
  await page.keyboard.type("autolyse");
  await page.locator(".search ol b", { hasText: "Going further" }).waitFor();
  await page.keyboard.press("Enter");
  await expectText(title(), "Flour");
  await expectText(page.locator("#toast"), "Reading depth is now Deep");
  assert.ok(await visible("h2:has-text('Going further')"));

  await page.keyboard.press("/");
  await page.keyboard.type("zzz");
  await expectText(page.locator(".search .none"), "Nothing in the book matches");
});

test("an exercise shows its solution and comes back for review", async () => {
  await open("Baker's Percentage");
  await page.evaluate(() => document.querySelector(".spread #ex-1 .show").focus());
  assert.ok(await visible("#ex-1"), "focus turns to the page of the exercise");
  await inBook("#ex-1 .show").click();
  await expectText(page.locator(".sheet"), "350");
  await page.click("text=Missed it");
  await expectText(page.locator(".review"), "Next exercise tomorrow");
  assert.equal(await inBook("#ex-1").getAttribute("data-status"), "Review tomorrow");
});

test("formulas, sources, links and diagrams answer a click", async () => {
  await open("Baker's Percentage");
  await inBook(".eq").click();
  await expectText(page.locator(".sheet dl"), "sum");
  await page.click(".sheet .close");
  assert.ok(await inBook(".box.plain").isVisible());
  await inBook("section a.ref:has-text('Flour')").click();
  await expectText(title(), "Flour");
  await inBook("a.fn").first().click();
  await expectText(page.locator("#note"), "Miller's Notebook");
  await page.keyboard.press("Escape");
  await inBook(".diagram svg").click();
  await page.locator(".sheet .drawing svg").waitFor();
  await page.keyboard.press("Escape");
  await page.click(".tabs button:has-text('Oven')");
  await inBook(".contents a:has-text('Fermentation')").click();
  await expectText(title(), "Fermentation");
});

test("reading options cut the pages again", async () => {
  await open("Baker's Percentage");
  await page.click(".aa");
  await page.click("#menu button:has-text('Fluent')");
  await inBook(".box.plain").waitFor({ state: "hidden" });
  await page.click("#menu button:has-text('XL')");
  await page.waitForFunction(() => getComputedStyle(document.querySelector(".spread .flow")).getPropertyValue("--size") === "21px");
  await page.keyboard.press("Escape");
  await page.click(".choice button:has-text('Essentials')");
  await inBook("h2:has-text('In code')").waitFor({ state: "hidden" });
});

test("the page numbers become exact, and a number opens its page", async () => {
  await open("Flour");
  await page.waitForFunction(() => vaultbook.book.numbering.missing === 0);
  const [first, total] = await page.evaluate(() => [vaultbook.book.numbering.first(2), vaultbook.book.numbering.total]);
  assert.ok(first % 2 === 1 && total % 2 === 0, "chapters start on a left-hand page");
  await page.keyboard.press("/");
  await page.keyboard.type(String(first));
  await expectText(page.locator(".search ol b"), "Go to page");
  await page.keyboard.press("Enter");
  await expectText(title(), "Fermentation");
  await expectText(page.locator(".turn span"), `Pages ${first} and ${first + 1} of ${total}`);
});

test("a small window shows one page", async () => {
  await open("Baker's Percentage");
  await page.setViewportSize({ width: 700, height: 900 });
  await page.locator(".book.single").waitFor();
  await page.keyboard.press("ArrowRight");
  await expectText(page.locator(".turn span"), /^Page/);
  const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
  assert.equal(wide, false, "nothing sticks out of the window");
});
