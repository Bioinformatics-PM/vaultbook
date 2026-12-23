// The reader: state, navigation, and what ties the pieces together.

import { $, h, inDays, toast, today } from "./dom.js";
import { call, openLink, vault } from "./backend.js";
import { DEPTHS, SIZES, layout } from "./layout.js";
import { chapterFlow, contentsFlow, pageOf } from "./flow.js";
import { Numbering } from "./numbering.js";
import { Reader } from "./reader.js";
import { drawPanel } from "./panel.js";
import { openDrawing, openFormula, openNote, openSolution } from "./sheets.js";
import { openSearch } from "./search.js";
import { planView } from "./plan.js";

const PAPERS = [
  ["day", "White paper", "#fcfdfc"],
  ["sepia", "Sepia paper", "#ecd9b0"],
  ["night", "Night", "#17201d"],
];

class App {
  async start() {
    const library = await call("library");
    this.settings = library.settings;
    layout.depth = this.settings.depth ?? 2;
    layout.size = this.settings.size ?? 1;
    layout.maths = this.settings.maths ?? "rusty";
    this.setPaper(this.settings.theme ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "night" : "day"), false);

    this.book = {
      ...library,
      learned: new Set(library.learned),
      byTitle: new Map(library.chapters.map((c, id) => [c.title, id])),
      depth: () => layout.depth,
    };
    this.book.numbering = new Numbering(this.book, () => this.refresh());
    document.title = this.book.title;

    /** What the book is open at: `{ id }` for a chapter, `{ part }` for a table of contents. */
    this.open = null;
    this.goal = this.readGoal();
    this.reader = new Reader({
      tabs: h(
        "nav",
        { class: "tabs", "aria-label": "Parts of the book" },
        library.parts.map((part, i) =>
          h(
            "button",
            { style: `--tab:${part.color}`, title: part.title, onclick: () => this.openPart(i) },
            h("span", {}, part.tab),
          ),
        ),
      ),
      onturn: () => this.turned(),
      onend: (step) => this.leave(step),
    });
    this.reader.el.style.cssText = "position:absolute;inset:0";

    this.listen();
    this.path = await this.pathTo(this.goal);
    this.reviews = await call("reviews");
    // The window decides the page format, and the format decides the page numbers.
    $("view").replaceChildren(this.reader.el);
    this.reader.resize();
    await this.book.numbering.start();

    const place = this.settings.place;
    const id = place && this.book.byTitle.get(place.chapter);
    if (id !== undefined && id !== null) await this.openChapter(id, { block: place.block });
    else await this.showPlan();
  }

  // Paths ---------------------------------------------------------------------------------------------

  /** A goal is a chapter, "all", or null to read front to back. It is saved by title: ids move with the notes. */
  readGoal() {
    const goal = this.settings.goal ?? null;
    return goal && goal !== "all" ? (this.book.byTitle.get(goal.chapter) ?? null) : goal;
  }

  async pathTo(goal, label) {
    const { chapters, goals } = this.book;
    if (goal === null) return { goal, linear: true, label: "Front to back", steps: chapters.map((_, id) => id) };
    const { done, todo } = await call("path", { goal: goal === "all" ? null : goal });
    const known = goals.find((g) => g.id === goal)?.label;
    label ??= goal === "all" ? "Everything, foundations first" : (known ?? chapters[goal].title);
    return { goal, label, steps: [...done, ...todo] };
  }

  async follow(path) {
    this.goal = path.goal;
    this.path = path;
    this.planned = undefined;
    const { goal } = path;
    this.save("goal", typeof goal === "number" ? { chapter: this.book.chapters[goal].title } : goal);
    const first = path.steps.find((id) => !this.book.learned.has(id)) ?? path.steps[0];
    await this.openChapter(first);
  }

  async setLearned(id, learned) {
    const { book } = this;
    if (learned) book.learned.add(id);
    else book.learned.delete(id);
    await call("set_learned", { id, learned });
    this.path = await this.pathTo(this.goal, this.path.label);
    if (document.body.dataset.view === "plan") await this.showPlan();
    else this.refresh();
    this.markLearned();
  }

  /** Chapter after or before the open one, along the path if it is on it. */
  neighbour(step) {
    const { id } = this.open;
    const { steps, linear } = this.path;
    const learned = this.book.learned;
    if (!linear && steps.includes(id)) {
      if (step > 0 && learned.has(id)) return steps.find((s) => !learned.has(s));
      return steps[steps.indexOf(id) + step];
    }
    return this.book.chapters[id + step] && id + step;
  }

  // Navigation ------------------------------------------------------------------------------------------

  async openChapter(id, { anchor, block, last, depth, again = false } = {}) {
    // A result hidden at the current depth: go as deep as it is.
    if (depth > layout.depth) {
      this.setDepth(depth, false);
      this.book.numbering.start();
      again = true;
      toast(`Reading depth is now ${DEPTHS[depth - 1]}.`);
    }
    if (this.open?.id === id && document.body.dataset.view === "book" && !again) {
      this.land(anchor, block);
      return;
    }
    const content = await call("chapter", { id });
    const flow = chapterFlow(this.book, id, content);
    this.show({ id }, this.book.chapters[id].part);
    const opened = await this.reader.open(flow, (f) => {
      if (last) return Infinity;
      if (anchor) return this.find(f, anchor);
      return block ? this.reader.placeOf(f, block) : 0;
    });
    if (!opened) return;
    this.book.numbering.set(id, this.reader.pages);
    this.markLearned();
    this.markReviews();
    this.refresh();
    if (anchor) this.flash(anchor);
  }

  async openPart(part, section) {
    this.show({ part }, part);
    const opened = await this.reader.open(contentsFlow(this.book, part), (f) =>
      section === undefined ? 0 : this.find(f, `section-${section}`),
    );
    if (opened) this.refresh();
  }

  openPage(number) {
    const { id, page } = this.book.numbering.locate(number);
    this.openChapter(id).then(() => this.reader.show(page));
  }

  async showPlan() {
    const plan = await planView(this);
    const scroll = document.querySelector(".plan")?.scrollTop ?? 0;
    document.body.dataset.view = "plan";
    $("view").replaceChildren(plan);
    plan.scrollTop = scroll;
    this.drawTop();
  }

  show(open, part) {
    this.open = open;
    document.documentElement.style.setProperty("--part", this.book.parts[part].color);
    if (document.body.dataset.view !== "book") {
      document.body.dataset.view = "book";
      $("view").replaceChildren(this.reader.el);
      if (this.reader.resize()) this.book.numbering.start();
    }
  }

  land(anchor, block) {
    const { reader } = this;
    if (anchor) {
      reader.show(this.find(reader.flow, anchor));
      this.flash(anchor);
    } else if (block !== undefined) reader.show(reader.placeOf(reader.flow, block));
    else reader.show(0);
  }

  find(flow, anchor) {
    const el = flow.querySelector(`#${CSS.escape(anchor)}`);
    return el ? pageOf(flow, el) : 0;
  }

  flash(anchor) {
    const el = this.reader.flow.querySelector(`#${CSS.escape(anchor)}`);
    const target = el?.localName === "section" ? el.querySelector("h2") : el;
    target?.classList.add("found");
    setTimeout(() => target?.classList.remove("found"), 1900);
  }

  /** The first or the last page is passed. */
  leave(step) {
    if (this.open.id === undefined) {
      const { sections } = this.book.parts[this.open.part];
      if (step > 0) this.openChapter(sections[0].first);
      else if (sections[0].first > 0) this.openChapter(sections[0].first - 1, { last: true });
      return;
    }
    const next = this.neighbour(step);
    if (next !== undefined) this.openChapter(next, { last: step < 0 });
    else if (step > 0) toast("This is the end of the path.");
  }

  // Drawing ----------------------------------------------------------------------------------------------

  turned() {
    this.drawFolios();
    if (this.open?.id === undefined) return;
    const place = { chapter: this.book.chapters[this.open.id].title, block: this.reader.place() };
    this.settings.place = place;
    clearTimeout(this.saving);
    this.saving = setTimeout(() => call("set", { key: "place", value: place }), 400);
  }

  refresh() {
    if (!this.reader?.flow || document.body.dataset.view !== "book") return;
    this.drawTop();
    this.drawFolios();
    drawPanel(this);
  }

  drawFolios() {
    const { reader, book, open } = this;
    const { page, pages, side } = reader;
    const { numbering } = book;
    const [left, right] = [reader.left.children, reader.right.children];
    if (open.id === undefined) {
      const title = book.parts[open.part].title;
      left[0].textContent = "Contents";
      left[1].textContent = title;
      right[0].textContent = title;
      right[1].textContent = "";
      reader.where.textContent = pages > side ? `Contents, ${page / side + 1} of ${Math.ceil(pages / side)}` : "Contents";
    } else {
      const chapter = book.chapters[open.id];
      const part = book.parts[chapter.part];
      const number = (i) => (page + i < pages + (pages % 2) ? numbering.label(open.id, page + i) : "");
      left[0].textContent = number(0);
      left[1].textContent = [part.title, part.sections[chapter.section].title].filter(Boolean).join(", ");
      right[0].textContent = chapter.title;
      right[1].textContent = number(1);
      const total = `${numbering.missing > 0 ? "~" : ""}${numbering.total.toLocaleString("en")}`;
      const shown = side === 2 ? `Pages ${number(0)} and ${number(1)}` : `Page ${number(0)}`;
      reader.where.textContent = `${shown} of ${total}`;
      const done = 1 - numbering.missing / book.chapters.length;
      reader.where.title = numbering.missing > 0 ? `Numbering the pages: ${Math.floor(100 * done)}%` : "";
    }
    const next = page + side >= pages && open.id !== undefined ? this.neighbour(1) : undefined;
    const label = next === undefined ? "Next page" : "Next chapter";
    if (reader.next.textContent !== label) reader.next.textContent = label;
    reader.next.title = next === undefined ? "" : book.chapters[next].title;
    reader.back.disabled = page === 0 && open.id !== undefined && this.neighbour(-1) === undefined;
  }

  drawTop() {
    const { book, open } = this;
    const inBook = document.body.dataset.view === "book";
    const crumbs = h("nav", { "aria-label": "Where you are" });
    if (inBook && open) {
      const chapter = book.chapters[open.id];
      const part = chapter?.part ?? open.part;
      crumbs.append(h("button", { onclick: () => this.openPart(part) }, book.parts[part].title));
      if (chapter) {
        const section = book.parts[part].sections[chapter.section].title;
        if (section) crumbs.append("/", h("button", { onclick: () => this.openPart(part, chapter.section) }, section));
        crumbs.append("/", h("b", {}, chapter.title));
      }
    }
    $("top").replaceChildren(
      h("button", { class: "home", onclick: () => this.showPlan(), title: "Parts and goals" }, book.title),
      crumbs,
      h("button", { class: "find", onclick: () => openSearch(this) }, `Search ${book.chapters.length} chapters, formulas, code`),
      h(
        "div",
        { class: "choice", role: "group", "aria-label": "Reading depth" },
        DEPTHS.map((label, i) =>
          h("button", { "aria-pressed": String(layout.depth === i + 1), onclick: () => this.setDepth(i + 1) }, label),
        ),
      ),
      h(
        "div",
        { class: "papers", role: "group", "aria-label": "Paper" },
        PAPERS.map(([name, label, color]) =>
          h(
            "button",
            { title: label, "aria-label": label, "aria-pressed": String(this.settings.theme === name), onclick: () => this.setPaper(name) },
            h("i", { style: `background:${color}` }),
          ),
        ),
      ),
      h("button", { class: "aa", "aria-label": "Text size and maths help", onclick: (e) => this.openMenu(e.currentTarget) }, "Aa"),
    );
  }

  /** Ticks on the page. They take the place of a circle, so no line moves. */
  markLearned() {
    for (const link of this.reader.flow?.querySelectorAll(".needs a, .ending a") ?? []) {
      link.classList.toggle("learned", this.book.learned.has(this.book.byTitle.get(link.dataset.to)));
    }
    const button = this.reader.flow?.querySelector('[data-do="learned"]');
    if (button) button.textContent = this.book.learned.has(this.open.id) ? "Learned, go on" : "I have learned this";
  }

  markReviews() {
    if (this.open?.id === undefined) return;
    for (const box of this.reader.flow.querySelectorAll(".exercise")) {
      const review = this.reviews.find((r) => r.id === this.open.id && r.exercise === Number(box.dataset.ex));
      if (review) box.dataset.status = `Review ${inDays(review.due - today())}`;
      else delete box.dataset.status;
    }
  }

  async loadReviews() {
    this.reviews = await call("reviews");
    this.markReviews();
    this.refresh();
  }

  // Settings ------------------------------------------------------------------------------------------------

  save(key, value) {
    this.settings[key] = value;
    call("set", { key, value });
  }

  setPaper(name, save = true) {
    document.documentElement.dataset.theme = name;
    this.settings.theme = name;
    if (save) {
      this.save("theme", name);
      this.drawTop();
    }
  }

  setDepth(depth, reopen = true) {
    layout.depth = depth;
    this.save("depth", depth);
    if (reopen) this.relayout();
  }

  /** Something changed where pages break: cut the open chapter again, at the same place. */
  async relayout() {
    if (document.body.dataset.view === "plan") {
      this.book.numbering.start();
      return this.showPlan();
    }
    const { open } = this;
    const block = this.reader.place();
    await this.book.numbering.start();
    if (open.id === undefined) return this.openPart(open.part);
    return this.openChapter(open.id, { block, again: true });
  }

  async openMenu(button) {
    const menu = $("menu");
    const pick = (key, value) => {
      layout[key] = value;
      this.save(key, value);
      draw();
      this.relayout();
    };
    const group = (label, key, options) =>
      h(
        "div",
        { class: "choice", role: "group", "aria-label": label },
        options.map(([value, text]) => h("button", { "aria-pressed": String(layout[key] === value), onclick: () => pick(key, value) }, text)),
      );
    const folder = vault && (await vault.current());
    const change = async (action) => {
      try {
        if (await action()) location.reload();
      } catch (error) {
        toast(String(error));
      }
    };
    const draw = () =>
      menu.replaceChildren(
        h("h3", {}, "Text size"),
        group("Text size", "size", SIZES.map((s, i) => [i, s.label])),
        h("h3", {}, "My maths"),
        group("My maths", "maths", [["rusty", "Rusty"], ["fluent", "Fluent"]]),
        h("p", {}, layout.maths === "rusty" ? "Formulas come with words. Click one to take it apart." : "Formulas stand alone. A click still explains them."),
        ...(vault
          ? [
              h("h3", {}, "Notes"),
              h("p", {}, folder ? `Read from ${folder}` : "The book inside the program."),
              h("button", { class: "action", onclick: () => change(vault.choose) }, "Open a folder"),
              folder && h("button", { class: "action", onclick: () => change(vault.useBuiltIn) }, "Built-in book"),
            ].filter(Boolean)
          : []),
      );
    draw();
    menu.showPopover();
    const at = button.getBoundingClientRect();
    menu.style.left = `${at.right - menu.offsetWidth}px`;
    menu.style.top = `${at.bottom + 8}px`;
  }

  // Events -----------------------------------------------------------------------------------------------------

  listen() {
    for (const event of ["keydown", "pointerdown", "wheel", "input"]) {
      addEventListener(event, () => this.book.numbering.pause(), { passive: true, capture: true });
    }
    addEventListener("keydown", (event) => this.key(event));
    this.reader.el.addEventListener("click", (event) => this.click(event));
    $("note").addEventListener("click", (event) => this.click(event));
    $("sheet").addEventListener("click", (event) => this.click(event));

    let turned = 0;
    this.reader.el.addEventListener("wheel", (event) => {
      if (event.ctrlKey || performance.now() - turned < 260 || Math.abs(event.deltaY) < 8) return;
      turned = performance.now();
      this.reader.turn(Math.sign(event.deltaY));
    }, { passive: true });

    let resizing;
    addEventListener("resize", () => {
      clearTimeout(resizing);
      resizing = setTimeout(() => {
        if (document.body.dataset.view !== "book") return;
        const block = this.reader.flow && this.reader.place();
        if (!this.reader.resize()) return;
        this.book.numbering.start();
        const { open } = this;
        if (open?.id === undefined) return;
        this.openChapter(open.id, { block, again: true });
      }, 120);
    });
  }

  key(event) {
    if (document.querySelector("dialog[open]")) return;
    const find = event.key === "/" || ((event.ctrlKey || event.metaKey) && ["f", "k"].includes(event.key.toLowerCase()));
    if (find) {
      event.preventDefault();
      openSearch(this);
      return;
    }
    if (document.body.dataset.view !== "book" || event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.target.closest("button, input, a") && [" ", "Enter"].includes(event.key)) return;
    const actions = {
      ArrowRight: () => this.reader.turn(1),
      PageDown: () => this.reader.turn(1),
      " ": () => this.reader.turn(event.shiftKey ? -1 : 1),
      ArrowLeft: () => this.reader.turn(-1),
      PageUp: () => this.reader.turn(-1),
      Home: () => this.reader.show(0),
      End: () => this.reader.show(Infinity),
    };
    if (actions[event.key]) {
      event.preventDefault();
      actions[event.key]();
    }
  }

  click(event) {
    const target = event.target.closest("a, button, figure, [data-tex]");
    if (!target) return;
    if (target.matches("a")) {
      event.preventDefault();
      this.followLink(target);
    } else if (target.matches(".show")) {
      openSolution(this, target.closest(".exercise"));
    } else if (target.matches(".copy")) {
      const lines = target.closest(".bar").nextElementSibling.textContent;
      navigator.clipboard.writeText(lines).then(() => toast("Copied."));
    } else if (target.dataset.do === "learned") {
      this.finish();
    } else if (target.dataset.do === "goal") {
      this.pathTo(this.open.id).then((path) => this.follow(path));
    } else if (target.dataset.tex) {
      if (getSelection().isCollapsed) openFormula(this, target.dataset.tex);
    } else if (target.matches("figure") && target.querySelector("img, svg") && !target.closest("dialog")) {
      openDrawing(target);
    }
  }

  followLink(link) {
    const { to, at, part, section } = link.dataset;
    const href = link.getAttribute("href");
    if (link.matches(".fn")) return openNote(this, link);
    $("note").hidePopover();
    if (link.matches(".ext")) return openLink(href);
    $("sheet").close();
    if (to) return this.openChapter(this.book.byTitle.get(to), { anchor: at || undefined });
    if (part) return this.openPart(Number(part), section && Number(section));
    if (href.length > 1) this.land(href.slice(1));
  }

  /** Marks the open chapter as learned and goes on. */
  async finish() {
    const { id } = this.open;
    if (!this.book.learned.has(id)) await this.setLearned(id, true);
    const next = this.neighbour(1);
    if (next !== undefined) await this.openChapter(next);
    else toast("Path complete.");
  }
}

const app = new App();
// For the tests, and for a look from the console.
window.vaultbook = app;
app.start().catch((error) => {
  console.error(error);
  $("view").replaceChildren(h("p", { style: "padding:40px;font-size:18px" }, `The book could not be opened. ${error}`));
});
