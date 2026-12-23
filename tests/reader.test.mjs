// Drives the interface in a browser, over the development server and the sample vault.
//
//   cargo build && npm ci --prefix tests && npm test --prefix tests

import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, afterEach, before, beforeEach, test } from "node:test";
import { chromium } from "playwright";
import { FRENCH, NOUNS } from "../ui/js/french.js";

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
  server = spawn(program, [join(ROOT, "tests/vault"), PORT, join(folder, "data")]);
  await new Promise((resolve, reject) => {
    server.stdout.on("data", (text) => String(text).includes("http://") && resolve());
    server.on("error", reject);
    server.on("exit", () => reject(new Error("the development server stopped")));
  });
  problems = [];
  page = await browser.newPage({ viewport: { width: 1440, height: 900 }, locale: "en-US" });
  page.setDefaultTimeout(8000);
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => message.type() === "error" && problems.push(message.text()));
  await page.goto(`http://127.0.0.1:${PORT}/`);
  await loaded();
});
afterEach(async () => {
  await page?.close();
  server?.kill();
  rmSync(folder, { recursive: true });
  assert.deepEqual(problems, [], "the page reported errors");
});

/** The dashboard comes first, then its book. */
const loaded = () => page.waitForFunction(() => vaultbook.reader && document.querySelector(".board"));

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
  await page.click(".hero button:has-text('Choose a goal')");
  await expectText(page.locator(".plan h1"), "Bread, the book");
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
  await loaded();
  await expectText(page.locator(".hero h1"), "Baker's Percentage");
  await expectText(page.locator(".progress .figure"), "1 of 3 chapters learned");
  await page.click(".hero button:has-text('Continue reading')");
  await expectText(title(), "Baker's Percentage");
  await expectText(page.locator(".turn span"), folio);
  await expectText(page.locator(".path-head"), "1 of 3 learned");
  assert.equal(await page.locator("html").getAttribute("data-theme"), "night");
});

test("several books are kept apart, and one can be taken off", async () => {
  const notes = join(folder, "Cooking");
  cpSync(join(ROOT, "tests/vault/01-Ingredients"), join(notes, "01-Basics"), { recursive: true });
  page.on("dialog", (dialog) => dialog.accept(notes));
  await page.click("#side button:has-text('Add a book')");
  await expectText(page.locator(".plan h1"), "Cooking");
  await page.click(".plan button:has-text('Start this path')");
  await expectText(page.locator(".top nav"), "Cooking");
  await page.click(".steps li:first-child input");
  await expectText(page.locator(".path-head"), "1 of ");

  await page.click(".top .logo");
  await expectText(page.locator("#side .item[title='Cooking'] small"), /[1-9]\d?%/);
  await expectText(page.locator("#side .item[title='Bread, the book'] small"), "0%");
  await page.reload();
  await loaded();
  assert.equal(await page.evaluate(() => vaultbook.book.title), "Cooking", "the last book opens first");

  await page.locator(".volume", { hasText: "Cooking" }).hover();
  await page.click(".volume .remove");
  await page.click(".sheet button:has-text('Take off')");
  await expectText(page.locator(".hero"), "Bread, the book");
  assert.deepEqual(await page.locator(".cover:not(.add) b").allTextContents(), ["Bread, the book"]);
});

test("a folder that is not a book says so", async () => {
  page.on("dialog", (dialog) => dialog.accept(join(folder, "nothing here")));
  await page.click("#side button:has-text('Add a book')");
  await expectText(page.locator(".sheet"), "This folder cannot be opened as a book.");
  // The browser reports the refusal too.
  problems = problems.filter((text) => !text.includes("Failed to load resource"));
});

test("the interface speaks French, and is asked only once", async () => {
  await page.click("#side footer button:has-text('FR')");
  await expectText(page.locator(".hero h1"), "On commence par où ?");
  await page.click("#side button:has-text('Rechercher')");
  await page.keyboard.type("Flour");
  await expectText(page.locator(".search .kinds"), "Exercices");
  await page.locator(".search ol b", { hasText: "Flour" }).first().waitFor();
  await page.keyboard.press("Enter");
  await expectText(inBook(".opener"), "Étape 1");
  await inBook("button:has-text('C’est appris')").click();
  await page.reload();
  await loaded();
  await expectText(page.locator(".progress .figure"), "1 sur 3 chapitres appris");
  await page.click("#side button:has-text('Réglages')");
  await page.click(".sheet button:has-text('English')");
  await expectText(page.locator(".progress .figure"), "1 of 3 chapters learned");
});

test("every sentence has its French", async () => {
  const sources = readdirSync(join(ROOT, "ui/js")).map((name) => readFileSync(join(ROOT, "ui/js", name), "utf8")).join("\n");
  const written = [...sources.matchAll(/\bt\("((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]);
  const nouns = [...sources.matchAll(/\bcount\([^"\n]*?"(\w+)"\)/g)].map((m) => m[1]);
  const math = readFileSync(join(ROOT, "crates/core/src/math.rs"), "utf8");
  const symbols = [...math.matchAll(/^ {4}\[.*?\] "[^"]*" "([^"]*)" "([^"]*)" "[^"]*";$/gm)].flatMap((m) => [m[1], m[2]]);
  const lists = await page.evaluate(async () => {
    const [{ DEPTHS }, { KINDS }, { PAPERS }] = await Promise.all(["layout", "search", "settings"].map((name) => import(`/js/${name}.js`)));
    const kinds = KINDS.flatMap(([kind, label]) => [label, kind && kind[0].toUpperCase() + kind.slice(1)]);
    return [...DEPTHS, ...kinds.filter(Boolean), ...PAPERS.map(([, label]) => label)];
  });
  assert.ok(written.length > 100 && nouns.length > 10 && symbols.length > 80 && lists.length > 15, "the sentences are found");
  const missing = [...written, ...symbols, ...lists, "Show the solution", "Copy"].filter((text) => !FRENCH[text]);
  assert.deepEqual([...new Set(missing)], []);
  assert.deepEqual(nouns.filter((noun) => !NOUNS[noun]), []);
});

test("a PDF has the pages its contents announce", async () => {
  await page.click("#side button:has-text('Save as PDF')");
  await page.click(".export .rows label:has-text('The whole book')");
  await page.click(".export .choice button:has-text('Deep')");
  await page.click(".export .tick");
  assert.ok(await page.isChecked(".export .rows label:has-text('The whole book') input"));
  assert.equal(await page.isChecked(".export .tick input"), false);
  await page.click(".export button:has-text('Make the PDF')");
  await expectText(page.locator(".sheet h2"), "One step left");
  await page.waitForFunction(() => document.querySelectorAll("#print .flow").length === 4);
  assert.equal(await page.locator("#print .solutions").count(), 0);
  await page.click(".sheet button:has-text('Done')");
  assert.equal(await page.locator("#print > *").count(), 0, "nothing is left behind");
  const { pages, contents } = await page.evaluate(async () => {
    const { layOut } = await import("/js/export.js");
    const { book } = vaultbook;
    const groups = book.parts.map((part, i) => ({ title: part.title, color: part.color, ids: book.chapters.flatMap((c, id) => (c.part === i ? [id] : [])) }));
    const pages = await layOut(vaultbook, { title: book.title, groups, depth: 3, solutions: true });
    return { pages, contents: [...document.querySelectorAll("#print .listing .folio")].map((el) => Number(el.textContent)) };
  });
  const file = (await page.pdf({ preferCSSPageSize: true, printBackground: true })).toString("latin1");
  assert.equal(file.match(/\/Type \/Page\b/g).length, pages);
  assert.equal(contents[0], 3, "after the cover and the contents");
  assert.ok(contents.length === 3 && contents[1] > contents[0] && contents[2] > contents[1] && contents[2] <= pages);
  assert.equal(await page.locator("#print .solutions").count(), 1, "only one chapter has exercises");
});

test("a big book is saved as several files, one per part when it fits", async () => {
  const files = await page.evaluate(async () => {
    const { volumes } = await import("/js/export.js");
    const part = (title, size) => ({ title, ids: Array.from({ length: size }, (_, i) => i) });
    const cut = (...groups) => volumes({ title: "All", groups }).map((f) => [f.volume, f.title, f.groups.map((g) => g.ids.length)]);
    return [cut(part("A", 3), part("B", 4)), cut(part("A", 140), part("B", 80), part("C", 60)), cut(part("All", 310))];
  });
  assert.deepEqual(files, [
    [["", "All", [3, 4]]],
    [["1 A", "A", [140]], ["2", "All, volume 2", [80, 60]]],
    [["1", "All, volume 1", [150]], ["2", "All, volume 2", [150]], ["3", "All, volume 3", [10]]],
  ]);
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
  const wide = () => page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
  assert.equal(await wide(), false, "nothing sticks out of the window");
  await page.click(".top .logo");
  await page.locator(".board").waitFor();
  assert.equal(await wide(), false, "nor on the dashboard");
});
