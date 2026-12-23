// The open book: shows a flow two pages at a time and turns the pages.

import { PAGE, fit, layout, pageHeight } from "./layout.js";
import { pageCount, pageOf, settle } from "./flow.js";
import { h } from "./dom.js";
import { t } from "./i18n.js";

export class Reader {
  /** `onturn` is told about every change of page, `onend(step)` about leaving a flow. */
  constructor({ tabs, onturn, onend }) {
    this.onturn = onturn;
    this.onend = onend;
    this.asked = 0;
    this.page = 0;
    this.pages = 1;
    this.side = 2;
    this.left = h("div", { class: "running left" }, h("span"), h("span"));
    this.right = h("div", { class: "running right" }, h("span"), h("span"));
    this.spread = h("div", { class: "spread" }, this.left, this.right);
    this.book = h("div", { class: "book" }, h("div", { class: "sheets" }), this.spread, tabs);
    this.back = h("button", { class: "action", onclick: () => this.turn(-1) }, t("Previous page"));
    this.next = h("button", { class: "action main", onclick: () => this.turn(1) }, t("Next page"));
    this.where = h("span");
    this.stage = h("div", { class: "stage" }, this.book);
    this.el = h("div", {}, this.stage, h("div", { class: "turn" }, this.back, this.where, this.next));
    // Tab can reach a link on another page: go to that page.
    this.spread.addEventListener("focusin", (event) => {
      if (this.flow?.contains(event.target)) this.show(pageOf(this.flow, event.target), false);
    });
  }

  /** Puts a flow on the pages. `at(flow)` picks the page to open. */
  async open(flow, at) {
    const ticket = ++this.asked;
    flow.style.visibility = "hidden";
    this.spread.append(flow);
    await settle(flow);
    if (ticket !== this.asked) {
      // Another flow was asked for meanwhile.
      flow.remove();
      return false;
    }
    const old = this.flow;
    this.flow = flow;
    this.pages = pageCount(flow);
    this.page = -1;
    this.show(at?.(flow) ?? 0, false);
    old?.remove();
    flow.style.visibility = "";
    return true;
  }

  /** Scales the book to the window. Returns true if the page format changed. */
  resize() {
    const { clientWidth, clientHeight } = this.stage;
    if (clientWidth === 0) return false;
    const { format, pages, scale } = fit(clientWidth, clientHeight);
    const changed = format !== layout.format;
    layout.format = format;
    this.side = pages;
    document.documentElement.style.setProperty("--page-height", `${pageHeight()}px`);
    this.book.classList.toggle("single", pages === 1);
    const [width, height] = [PAGE * pages + 34, pageHeight()];
    this.book.style.width = `${width}px`;
    this.book.style.transform = `scale(${scale}) translate(${-(width - 26) / 2}px, ${-height / 2}px)`;
    if (this.flow && !changed) this.show(this.page, false);
    return changed;
  }

  show(page, animate = true) {
    const last = this.pages - 1;
    page = Math.min(Math.max(page, 0), last);
    page -= page % this.side;
    const direction = Math.sign(page - this.page);
    if (page === this.page && this.flow.style.transform) return;
    this.page = page;
    this.flow.style.transform = `translateX(${-page * PAGE}px)`;
    if (animate && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
      const [from, to] = [-page * PAGE + direction * 26, -page * PAGE];
      const frames = [
        { transform: `translateX(${from}px)`, opacity: 0.15 },
        { transform: `translateX(${to}px)`, opacity: 1 },
      ];
      this.flow.animate(frames, { duration: 170, easing: "ease-out" });
    }
    this.onturn();
  }

  turn(step) {
    const page = this.page + step * this.side;
    if (page < 0 || page >= this.pages) this.onend(step);
    else this.show(page);
  }

  /** Index of the first block that starts on the open pages, to find the place again after a change of layout. */
  place() {
    const blocks = this.blocks(this.flow);
    const index = blocks.findIndex((el) => el.getClientRects().length > 0 && pageOf(this.flow, el) >= this.page);
    return Math.max(0, index);
  }

  placeOf(flow, index) {
    const block = this.blocks(flow)[index];
    return block ? pageOf(flow, block) : 0;
  }

  blocks(flow) {
    return [...flow.querySelectorAll(":scope > *, :scope > section > *")];
  }
}
