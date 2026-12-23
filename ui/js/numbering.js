// Page numbers of the whole book.
// Only the browser knows where pages break, so every chapter is laid out once in a hidden copy of
// the page, while the reader is idle. Counts are kept: the work is done once per layout. Until it is
// finished, missing counts are estimated and the numbers that depend on them are shown with "~".

import { call } from "./backend.js";
import { chapterFlow, pageCount, settle } from "./flow.js";
import { layoutKey } from "./layout.js";
import { $ } from "./dom.js";

const BATCH = 20;
const IDLE = 700;

export class Numbering {
  constructor(book, onchange) {
    this.book = book;
    this.onchange = onchange;
    this.counts = [];
    this.starts = [];
    this.key = null;
    this.busyUntil = 0;
  }

  /** Loads the counts of the current layout, then measures what is missing. */
  async start() {
    const key = layoutKey();
    if (key === this.key) return;
    this.key = key;
    const counts = await call("pages", { layout: key });
    if (key !== this.key) return;
    this.counts = counts;
    this.update();
    this.measure(key);
  }

  /** The reader is doing something: wait before using the processor. */
  pause() {
    this.busyUntil = performance.now() + IDLE;
  }

  set(id, pages) {
    if (this.counts[id] === pages) return;
    this.counts[id] = pages;
    this.update();
    call("save_pages", { layout: this.key, counts: [[id, pages]] });
  }

  get missing() {
    return this.counts.reduce((n, c) => n + (c === null ? 1 : 0), 0);
  }

  get total() {
    return this.starts.at(-1) ?? 0;
  }

  /** First page of a chapter, from 1. */
  first(id) {
    return (this.starts[id] ?? 0) + 1;
  }

  /** Page number as printed, with "~" as long as it can still move. */
  label(id, page = 0) {
    return `${id > this.exactUpTo ? "~" : ""}${(this.first(id) + page).toLocaleString("en")}`;
  }

  /** Chapter and page behind a page number. */
  locate(number) {
    const id = Math.max(0, this.starts.findLastIndex((start) => start < number));
    return { id: Math.min(id, this.book.chapters.length - 1), page: number - this.first(id) };
  }

  update() {
    const minutes = (id) => this.book.chapters[id].minutes[this.book.depth() - 1] + 1.5 * this.book.chapters[id].exercises;
    let [pages, weight] = [0, 0];
    this.counts.forEach((c, id) => {
      if (c !== null) [pages, weight] = [pages + c, weight + minutes(id)];
    });
    const rate = weight > 0 ? pages / weight : 0.85;
    this.exactUpTo = this.counts.indexOf(null);
    if (this.exactUpTo < 0) this.exactUpTo = Infinity;
    this.starts = [0];
    this.counts.forEach((c, id) => {
      const size = c ?? Math.max(2, Math.round(minutes(id) * rate));
      // A chapter always opens on a left-hand page.
      this.starts.push(this.starts[id] + size + (size % 2));
    });
    this.onchange();
  }

  async measure(key) {
    const press = $("press");
    let batch = [];
    const save = async () => {
      if (batch.length > 0) await call("save_pages", { layout: key, counts: batch });
      batch = [];
    };
    for (let id = 0; id < this.counts.length; id++) {
      if (this.counts[id] !== null) continue;
      await quiet(this);
      if (key !== this.key) break;
      const flow = chapterFlow(this.book, id, await call("chapter", { id }));
      press.replaceChildren(flow);
      await settle(flow);
      const pages = pageCount(flow);
      if (key !== this.key) break;
      this.counts[id] = pages;
      batch.push([id, pages]);
      if (batch.length === BATCH) {
        this.update();
        await save();
      }
    }
    press.replaceChildren();
    await save();
    if (key === this.key) this.update();
  }
}

/** Resolves when the browser has nothing to do and the reader has been still for a moment. */
async function quiet(numbering) {
  do {
    await new Promise((resolve) => (window.requestIdleCallback ?? setTimeout)(resolve, { timeout: 300 }));
    const wait = numbering.busyUntil - performance.now();
    if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait));
  } while (performance.now() < numbering.busyUntil);
}
