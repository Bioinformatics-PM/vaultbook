// The program: its state, navigation, and what ties the pieces together.

import { $, h, today, toast } from "./dom.js";
import { call, chooseFolder, openLink } from "./backend.js";
import { DEPTHS, layout } from "./layout.js";
import { chapterFlow, contentsFlow, pageOf } from "./flow.js";
import { count, inDays, language, number, percent, setLanguage, t } from "./i18n.js";
import { Numbering } from "./numbering.js";
import { Reader } from "./reader.js";
import { drawPanel } from "./panel.js";
import { drawSide, logo } from "./side.js";
import { depths, openPageMenu, papers } from "./settings.js";
import { homeView } from "./home.js";
import { icon } from "./icons.js";
import { openDrawing, openFormula, openNote, openSolution, showSheet } from "./sheets.js";
import { openExport } from "./export.js";
import { openSearch } from "./search.js";
import { planView } from "./plan.js";

/** Preferences that were settings of each book until 0.1.1. */
const SHARED = ["theme", "size", "maths"];

class App {
  async start() {
    await this.loadShelf();
    const { preferences, books } = this.shelf;
    setLanguage(preferences.language ?? (navigator.language.startsWith("fr") ? "fr" : "en"));
    this.setPaper(preferences.theme ?? (matchMedia("(prefers-color-scheme: dark)").matches ? "night" : "day"));
    this.listen();
    this.showHome();
    const last = books.find((b) => b.id === preferences.last && !b.missing) ?? books[0];
    await this.openBook(last.id);
    if (this.view === "home") this.showHome();
  }

  // Books ---------------------------------------------------------------------------------------------

  async loadShelf() {
    this.shelf = await call("shelf", { today: today() });
  }

  /** Loads a book and makes it the current one. False if another one was asked for meanwhile. */
  async openBook(id) {
    if (this.book?.id === id) return true;
    const ticket = (this.asked = {});
    const ask = (cmd, args) => call(cmd, { ...args, book: id });
    const [library, reviews] = await Promise.all([ask("library"), ask("reviews")]);
    if (ticket !== this.asked) return false;

    this.book?.numbering.stop();
    this.settings = library.settings;
    const { preferences } = this.shelf;
    layout.depth = this.settings.depth ?? 2;
    layout.size = preferences.size ?? this.settings.size ?? 1;
    layout.maths = preferences.maths ?? this.settings.maths ?? "rusty";
    if (!preferences.theme && this.settings.theme) this.setPaper(this.settings.theme);
    for (const key of SHARED) if (this.settings[key] !== undefined) preferences[key] ??= this.settings[key];

    this.book = {
      ...library,
      id,
      call: ask,
      learned: new Set(library.learned),
      byTitle: new Map(library.chapters.map((c, i) => [c.title, i])),
      depth: () => layout.depth,
    };
    this.book.numbering = new Numbering(this.book, () => this.numbered());
    this.reviews = reviews;
    /** What the book is open at: `{ id }` for a chapter, `{ part }` for a table of contents. */
    this.open = null;
    this.planned = undefined;
    this.goal = this.readGoal();
    this.path = await this.pathTo(this.goal);
    this.newReader();
    this.prefer("last", id);
    await this.loadShelf();
    return true;
  }

  newReader() {
    this.reader = new Reader({
      tabs: h(
        "nav",
        { class: "tabs", "aria-label": t("Parts of the book") },
        this.book.parts.map((part, i) =>
          h("button", { style: `--tab:${part.color}`, title: part.title, onclick: () => this.openPart(i) }, h("span", {}, part.tab)),
        ),
      ),
      onturn: () => this.turned(),
      onend: (step) => this.leave(step),
    });
    this.reader.el.addEventListener("click", (event) => this.click(event));
    this.reader.el.addEventListener("wheel", (event) => this.wheel(event), { passive: true });
    // The window decides the page format, and the format decides the page numbers.
    const view = this.view;
    this.view = "book";
    $("view").append(this.reader.el);
    this.reader.resize();
    this.reader.el.remove();
    this.view = view;
    this.book.numbering.start();
  }

  async showBook(id) {
    try {
      if (await this.openBook(id)) await this.showPlan();
    } catch (error) {
      this.failed(t("This book cannot be opened."), error);
    }
  }

  async addBook() {
    const folder = await chooseFolder();
    if (!folder) return;
    toast(t("Opening the book"));
    try {
      const id = await call("add_book", { folder });
      await this.loadShelf();
      await this.showBook(id);
    } catch (error) {
      this.failed(t("This folder cannot be opened as a book."), error);
    }
  }

  removeBook({ id, title }) {
    const remove = async () => {
      $("sheet").close();
      await call("remove_book", { id });
      await this.loadShelf();
      if (this.book?.id === id) await this.openBook(this.shelf.books[0].id);
      this.showHome();
    };
    showSheet(
      h(
        "div",
        { class: "inside" },
        h("h2", {}, t("Take “{title}” off my books?", { title })),
        h("p", {}, t("The notes stay where they are. Your progress is kept too, and comes back if you add the folder again.")),
        h("div", { class: "actions" }, h("button", { class: "action main", onclick: remove }, t("Take off")), h("button", { class: "action", onclick: () => $("sheet").close() }, t("Keep"))),
      ),
    );
  }

  failed(sentence, error) {
    showSheet(h("div", { class: "inside" }, h("h2", {}, sentence), h("p", {}, String(error.message ?? error))));
  }

  // Paths ---------------------------------------------------------------------------------------------

  /** A goal is a chapter, "all", or null to read front to back. It is saved by title: ids move with the notes. */
  readGoal() {
    const goal = this.settings.goal ?? null;
    return goal && goal !== "all" ? (this.book.byTitle.get(goal.chapter) ?? null) : goal;
  }

  async pathTo(goal, label) {
    const { chapters, goals } = this.book;
    if (goal === null) return { goal, linear: true, label: t("Front to back"), steps: chapters.map((_, id) => id) };
    const { done, todo } = await this.book.call("path", { goal: goal === "all" ? null : goal });
    const known = goals.find((g) => g.id === goal)?.label;
    label ??= goal === "all" ? t("Everything, foundations first") : (known ?? chapters[goal].title);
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
    await book.call("set_learned", { id, learned });
    this.path = await this.pathTo(this.goal, this.path.label);
    await this.loadShelf();
    if (this.view === "plan") await this.showPlan();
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

  /** "home" for the dashboard, "plan" for the page of a book, "book" for its pages. */
  get view() {
    return document.body.dataset.view;
  }

  set view(name) {
    document.body.dataset.view = name;
  }

  /** The chapter on screen, if one is. */
  reading() {
    return this.view === "book" ? this.open?.id : undefined;
  }

  /** The chapter the reader stopped at, if it is still in the book. */
  lastChapter() {
    return this.book.byTitle.get(this.settings.place?.chapter);
  }

  resume() {
    return this.openChapter(this.lastChapter(), { block: this.settings.place.block });
  }

  async showHome() {
    if (this.view !== "home" && this.book) await this.loadShelf();
    this.showPage("home", homeView(this));
  }

  async showPlan() {
    this.showPage("plan", await planView(this));
  }

  showPage(name, page) {
    const scroll = this.view === name ? ($("view").firstElementChild?.scrollTop ?? 0) : 0;
    this.view = name;
    $("view").replaceChildren(page);
    page.scrollTop = scroll;
    document.title = name === "plan" ? `${this.book.title}, Vaultbook` : "Vaultbook";
    drawSide(this);
  }

  async openChapter(id, { anchor, block, last, depth, again = false } = {}) {
    // A result hidden at the current depth: go as deep as it is.
    if (depth > layout.depth) {
      this.setDepth(depth, false);
      this.book.numbering.start();
      again = true;
      toast(t("Reading depth is now {depth}.", { depth: t(DEPTHS[depth - 1]) }));
    }
    if (this.open?.id === id && this.view === "book" && !again) {
      this.land(anchor, block);
      return;
    }
    const content = await this.book.call("chapter", { id });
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

  show(open, part) {
    this.open = open;
    document.documentElement.style.setProperty("--part", this.book.parts[part].color);
    if (this.view !== "book") {
      this.view = "book";
      document.title = this.book.title;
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
    else if (step > 0) toast(t("This is the end of the path."));
  }

  // Drawing ----------------------------------------------------------------------------------------------

  turned() {
    this.drawFolios();
    if (this.open?.id === undefined) return;
    const place = { chapter: this.book.chapters[this.open.id].title, block: this.reader.place() };
    this.settings.place = place;
    clearTimeout(this.saving);
    const { book } = this;
    this.saving = setTimeout(() => book.call("set", { key: "place", value: place }), 400);
  }

  /** Page numbers became more exact. */
  numbered() {
    if (this.view === "book") this.refresh();
    else if (this.view === "home" && this.book.numbering.missing === 0) this.showHome();
  }

  refresh() {
    if (!this.reader?.flow || this.view !== "book") return;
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
      left[0].textContent = t("Contents");
      left[1].textContent = title;
      right[0].textContent = title;
      right[1].textContent = "";
      reader.where.textContent = pages > side ? t("Contents, {n} of {total}", { n: page / side + 1, total: Math.ceil(pages / side) }) : t("Contents");
    } else {
      const chapter = book.chapters[open.id];
      const part = book.parts[chapter.part];
      const folio = (i) => (page + i < pages + (pages % 2) ? numbering.label(open.id, page + i) : "");
      left[0].textContent = folio(0);
      left[1].textContent = [part.title, part.sections[chapter.section].title].filter(Boolean).join(", ");
      right[0].textContent = chapter.title;
      right[1].textContent = folio(1);
      const total = `${numbering.missing > 0 ? "~" : ""}${number(numbering.total)}`;
      const shown = side === 2 ? "Pages {left} and {right} of {total}" : "Page {left} of {total}";
      reader.where.textContent = t(shown, { left: folio(0), right: folio(1), total });
      const done = 1 - numbering.missing / book.chapters.length;
      reader.where.title = numbering.missing > 0 ? t("Numbering the pages: {done}", { done: percent(done) }) : "";
    }
    const next = page + side >= pages && open.id !== undefined ? this.neighbour(1) : undefined;
    const label = next === undefined ? t("Next page") : t("Next chapter");
    if (reader.next.textContent !== label) reader.next.textContent = label;
    reader.next.title = next === undefined ? "" : book.chapters[next].title;
    reader.back.disabled = page === 0 && open.id !== undefined && this.neighbour(-1) === undefined;
  }

  /** The bar above the open book. */
  drawTop() {
    const { book, open } = this;
    const chapter = book.chapters[open.id];
    const part = chapter?.part ?? open.part;
    const section = chapter && book.parts[part].sections[chapter.section].title;
    $("top").replaceChildren(
      logo(this),
      h(
        "nav",
        { "aria-label": t("Where you are") },
        h("button", { onclick: () => this.showPlan() }, book.title),
        "/",
        h("button", { onclick: () => this.openPart(part) }, book.parts[part].title),
        section && "/",
        section && h("button", { onclick: () => this.openPart(part, chapter.section) }, section),
      ),
      h("button", { class: "find", onclick: () => openSearch(this) }, icon("search"), h("span", {}, t("Search {chapters}, formulas, code", { chapters: count(book.chapters.length, "chapter") }))),
      depths(this),
      papers(this),
      h("button", { class: "round", title: t("Save as PDF"), "aria-label": t("Save as PDF"), onclick: () => openExport(this) }, icon("pdf")),
      h("button", { class: "round aa", title: t("Text size and maths help"), "aria-label": t("Text size and maths help"), onclick: (e) => openPageMenu(this, e.currentTarget) }, "Aa"),
    );
  }

  /** Ticks on the page. They take the place of a circle, so no line moves. */
  markLearned() {
    for (const link of this.reader.flow?.querySelectorAll(".needs a, .ending a") ?? []) {
      link.classList.toggle("learned", this.book.learned.has(this.book.byTitle.get(link.dataset.to)));
    }
    const button = this.reader.flow?.querySelector('[data-do="learned"]');
    if (button) button.textContent = this.book.learned.has(this.open.id) ? t("Learned, go on") : t("I have learned this");
  }

  markReviews() {
    if (this.open?.id === undefined) return;
    for (const box of this.reader.flow.querySelectorAll(".exercise")) {
      const review = this.reviews.find((r) => r.id === this.open.id && r.exercise === Number(box.dataset.ex));
      if (review) box.dataset.status = t("Review {when}", { when: inDays(review.due - today()) });
      else delete box.dataset.status;
    }
  }

  async loadReviews() {
    this.reviews = await this.book.call("reviews");
    this.markReviews();
    this.refresh();
  }

  // Settings ------------------------------------------------------------------------------------------------

  /** Keeps a setting of the open book. */
  save(key, value) {
    this.settings[key] = value;
    this.book.call("set", { key, value });
  }

  /** Keeps a setting of the program. */
  prefer(key, value) {
    this.shelf.preferences[key] = value;
    call("prefer", { key, value });
  }

  changeLanguage(name) {
    if (name === language) return;
    setLanguage(name);
    this.prefer("language", name);
    if (!this.book) return this.showHome();
    if (this.path.linear || this.goal === "all") this.path.label = this.goal === "all" ? t("Everything, foundations first") : t("Front to back");
    // The labels of the reader and the words around the text change too.
    const place = this.view === "book" && { open: this.open, block: this.reader.place() };
    this.newReader();
    if (!place) return this.view === "home" ? this.showHome() : this.showPlan();
    this.view = "";
    return place.open.id === undefined ? this.openPart(place.open.part) : this.openChapter(place.open.id, { block: place.block });
  }

  setPaper(name) {
    this.theme = name;
    document.documentElement.dataset.theme = name;
  }

  changePaper(name) {
    this.setPaper(name);
    this.prefer("theme", name);
    this.refresh();
  }

  changeLayout(key, value) {
    layout[key] = value;
    this.prefer(key, value);
    this.relayout();
  }

  setDepth(depth, reopen = true) {
    layout.depth = depth;
    this.save("depth", depth);
    if (reopen) this.relayout();
  }

  /** Something changed where pages break: cut the open chapter again, at the same place. */
  async relayout() {
    if (this.view !== "book") {
      this.book.numbering.start();
      return this.view === "home" ? this.showHome() : this.showPlan();
    }
    const { open } = this;
    const block = this.reader.place();
    await this.book.numbering.start();
    if (open.id === undefined) return this.openPart(open.part);
    return this.openChapter(open.id, { block, again: true });
  }

  // Events -----------------------------------------------------------------------------------------------------

  listen() {
    for (const event of ["keydown", "pointerdown", "wheel", "input"]) {
      addEventListener(event, () => this.book?.numbering.pause(), { passive: true, capture: true });
    }
    addEventListener("keydown", (event) => this.key(event));
    $("note").addEventListener("click", (event) => this.click(event));
    $("sheet").addEventListener("click", (event) => this.click(event));

    let resizing;
    addEventListener("resize", () => {
      clearTimeout(resizing);
      resizing = setTimeout(() => this.resized(), 120);
    });
  }

  resized() {
    // The export needs the page format to stay as it is.
    if (this.view !== "book" || this.exporting) return;
    const block = this.reader.flow && this.reader.place();
    if (!this.reader.resize()) return;
    this.book.numbering.start();
    if (this.open?.id !== undefined) this.openChapter(this.open.id, { block, again: true });
  }

  wheel(event) {
    if (event.ctrlKey || performance.now() - (this.wheeled ?? 0) < 260 || Math.abs(event.deltaY) < 8) return;
    this.wheeled = performance.now();
    this.reader.turn(Math.sign(event.deltaY));
  }

  key(event) {
    if (!this.book || document.querySelector("dialog[open]")) return;
    const find = event.key === "/" || ((event.ctrlKey || event.metaKey) && ["f", "k"].includes(event.key.toLowerCase()));
    if (find) {
      event.preventDefault();
      openSearch(this);
      return;
    }
    if (this.view !== "book" || event.ctrlKey || event.metaKey || event.altKey) return;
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
      navigator.clipboard.writeText(lines).then(() => toast(t("Copied.")));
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
    else toast(t("Path complete."));
  }
}

const app = new App();
// For the tests, and for a look from the console.
window.vaultbook = app;
app.start().catch((error) => {
  console.error(error);
  app.failed(t("The book could not be opened."), error);
});
