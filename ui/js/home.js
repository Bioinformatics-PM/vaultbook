// The dashboard: where the reader stopped, how far they are, what to review, and their books.

import { h, meter, today } from "./dom.js";
import { count, duration, inDays, number, t } from "./i18n.js";
import { icon, partIcon } from "./icons.js";
import { minutesOf, partProgress } from "./plan.js";

export function homeView(app) {
  const { book } = app;
  return h(
    "div",
    { class: "home page" },
    hero(app),
    book && h("div", { class: "board" }, progress(app), h("div", { class: "column" }, path(app), reviews(app))),
    books(app),
  );
}

/** Tiles of the parts around the chapter to go back to. */
function hero(app) {
  const { book } = app;
  if (!book) return h("section", { class: "hero", "aria-busy": "true" }, h("div", {}, h("h1", {}, t("Opening the book"))));

  const tiles = book.parts
    .slice(0, 8)
    .map((part, i) =>
      h("button", { class: "tile", style: `--tab:${part.color}`, title: part.title, "aria-label": part.title, onclick: () => app.openPart(i) }, partIcon(part)),
    );
  const id = app.lastChapter();
  if (id === undefined) {
    const facts = { chapters: count(book.chapters.length, "chapter"), parts: count(book.parts.length, "part") };
    return h(
      "section",
      { class: "hero" },
      tiles,
      h(
        "div",
        {},
        h("p", {}, book.title),
        h("h1", {}, t("Where do you want to start?")),
        h("p", {}, t("{chapters} in {parts}. Pick a goal and the book puts them in order.", facts)),
        h(
          "div",
          { class: "actions" },
          h("button", { class: "action main", onclick: () => app.showPlan() }, t("Choose a goal")),
          h("button", { class: "action", onclick: () => app.openChapter(0) }, t("Start at page 1")),
        ),
      ),
    );
  }
  const chapter = book.chapters[id];
  const facts = [book.parts[chapter.part].title, t("page {page}", { page: book.numbering.label(id) }), duration(chapter.minutes[book.depth() - 1])];
  return h(
    "section",
    { class: "hero" },
    tiles,
    h(
      "div",
      {},
      h("p", {}, t("You stopped at")),
      h("h1", {}, chapter.title),
      h("p", {}, facts.join(" · ")),
      h(
        "div",
        { class: "actions" },
        h("button", { class: "action main", onclick: () => app.resume() }, t("Continue reading")),
        h("button", { class: "action", onclick: () => app.showPlan() }, t("Parts and goals")),
      ),
    ),
  );
}

function progress(app) {
  const { book } = app;
  return h(
    "section",
    { class: "card progress" },
    h("h2", {}, t("Progress")),
    h("p", { class: "figure" }, h("b", {}, number(book.learned.size)), " ", t("of {chapters} learned", { chapters: count(book.chapters.length, "chapter") })),
    h(
      "ul",
      {},
      book.parts.map((part, i) => {
        const { learned, total } = partProgress(book, i);
        return h(
          "li",
          { style: `--tab:${part.color}` },
          h(
            "button",
            { onclick: () => app.openPart(i) },
            h("span", { class: "sign" }, partIcon(part)),
            h("span", {}, part.title),
            meter(learned, total),
            h("small", {}, `${number(learned)} / ${number(total)}`),
          ),
        );
      }),
    ),
  );
}

function path(app) {
  const { book } = app;
  const { label, steps } = app.path;
  const left = steps.filter((id) => !book.learned.has(id));
  return h(
    "section",
    { class: "card" },
    h("h2", {}, t("Next on your path")),
    h("p", {}, left.length > 0 ? t("{path}: {chapters}, {time}", { path: label, chapters: count(left.length, "chapter"), time: duration(minutesOf(book, left)) }) : t("{path}: all learned.", { path: label })),
    h(
      "ol",
      { class: "lines" },
      left.slice(0, 3).map((id) => {
        const chapter = book.chapters[id];
        const part = book.parts[chapter.part];
        return h(
          "li",
          { style: `--tab:${part.color}` },
          h(
            "button",
            { onclick: () => app.openChapter(id) },
            h("span", { class: "sign" }, partIcon(part)),
            h("span", {}, chapter.title),
            h("small", {}, duration(chapter.minutes[book.depth() - 1])),
          ),
        );
      }),
    ),
    h("button", { class: "action", onclick: () => app.showPlan() }, t("Change goal")),
  );
}

function reviews(app) {
  const due = app.reviews.filter((r) => r.due <= today());
  const next = app.reviews.find((r) => r.due > today());
  const later = next ? t("Next exercise {when}.", { when: inDays(next.due - today()) }) : t("Answer an exercise in a chapter: it comes back here when it is time.");
  return h(
    "section",
    { class: "card reviews" },
    h("h2", {}, due.length > 0 ? t("{exercises} to review", { exercises: count(due.length, "exercise") }) : t("Nothing to review")),
    due.length === 0 && h("p", {}, later),
    h(
      "ol",
      { class: "lines" },
      due.slice(0, 4).map((r) =>
        h(
          "li",
          {},
          h(
            "button",
            { onclick: () => app.openChapter(r.id, { anchor: `ex-${r.exercise}` }) },
            h("span", { class: "sign" }, icon("review")),
            h("span", {}, app.book.chapters[r.id].title),
            h("small", {}, t("exercise {n}", { n: r.exercise })),
          ),
        ),
      ),
    ),
  );
}

function books(app) {
  const card = (entry) => {
    const facts = entry.missing
      ? t("The folder {folder} is gone.", { folder: entry.folder })
      : t("{done} of {chapters} learned", { done: number(entry.learned), chapters: count(entry.chapters, "chapter") });
    return h(
      "li",
      { class: "volume", style: `--tab:${entry.colors[0]}` },
      h(
        "button",
        { class: "cover", disabled: entry.missing, onclick: () => app.showBook(entry.id) },
        h("b", {}, entry.title),
        h("span", { "aria-hidden": "true" }, entry.colors.map((color) => h("i", { style: `background:${color}` }))),
      ),
      meter(entry.learned, entry.chapters),
      h("p", {}, facts),
      entry.folder && h("button", { class: "remove", title: t("Take off my books"), "aria-label": t("Take off my books"), onclick: () => app.removeBook(entry) }, icon("trash")),
    );
  };
  return h(
    "section",
    { class: "books" },
    h("h2", {}, t("My books")),
    h(
      "ul",
      {},
      app.shelf.books.map(card),
      h(
        "li",
        { class: "volume" },
        h("button", { class: "cover add", onclick: () => app.addBook() }, icon("plus"), h("b", {}, t("Add a book"))),
        h("p", {}, t("Any folder of Markdown notes, such as an Obsidian vault.")),
      ),
    ),
  );
}
