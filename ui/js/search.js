// Search over the whole book, from the keyboard.

import { $, h } from "./dom.js";
import { number, t } from "./i18n.js";

export const KINDS = [
  [null, "All"],
  ["chapter", "Chapters"],
  ["formula", "Formulas"],
  ["code", "Code"],
  ["exercise", "Exercises"],
  ["warning", "Warnings"],
  ["section", "Sections"],
];

export function openSearch(app) {
  const dialog = $("search");
  if (dialog.open || !app.book) return;
  let kind = null;
  let hits = [];
  let at = 0;
  let asked = 0;

  const input = h("input", {
    type: "search",
    placeholder: t("A chapter, a formula, a page number"),
    "aria-label": t("Search the book"),
    autocomplete: "off",
    spellcheck: "false",
  });
  const list = h("ol");
  const filters = h(
    "div",
    { class: "kinds" },
    KINDS.map(([value, label]) =>
      h("button", { type: "button", "aria-pressed": String(value === kind), onclick: (e) => filter(value, e.target) }, t(label)),
    ),
  );
  const form = h("form", {}, input, h("button", { type: "button", class: "action", onclick: () => dialog.close() }, t("Close")));

  const filter = (value, button) => {
    kind = value;
    for (const b of filters.children) b.setAttribute("aria-pressed", String(b === button));
    input.focus();
    run();
  };
  const go = (hit) => {
    dialog.close();
    if (hit.page) app.openPage(hit.page);
    else app.openChapter(hit.chapter, { anchor: hit.anchor, depth: hit.depth });
  };
  const mark = () => {
    [...list.children].forEach((li, i) => li.firstChild.classList?.toggle("on", i === at));
    list.children[at]?.scrollIntoView({ block: "nearest" });
  };

  const run = async () => {
    const query = input.value.trim();
    const ticket = ++asked;
    const found = query ? await app.book.call("search", { query, kind }) : [];
    if (ticket !== asked) return;
    const page = /^\d+$/.test(query) ? Number(query) : 0;
    hits = page > 0 && page <= app.book.numbering.total ? [{ page }, ...found] : found;
    at = 0;
    list.replaceChildren(...hits.map((hit) => h("li", {}, row(app, hit, () => go(hit)))));
    if (hits.length === 0 && query) list.append(h("li", {}, h("p", { class: "none" }, t("Nothing in the book matches “{query}”.", { query }))));
    mark();
  };

  input.addEventListener("input", run);
  form.addEventListener("submit", (event) => {
    event.preventDefault();
    if (hits[at]) go(hits[at]);
  });
  input.addEventListener("keydown", (event) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step || hits.length === 0) return;
    event.preventDefault();
    at = (at + step + hits.length) % hits.length;
    mark();
  });
  // Returning false here would cancel every click inside.
  dialog.onclick = (event) => {
    if (event.target === dialog) dialog.close();
  };
  dialog.replaceChildren(form, filters, list);
  dialog.showModal();
  input.focus();
}

function row(app, hit, onclick) {
  const { book } = app;
  if (hit.page) {
    const { id } = book.numbering.locate(hit.page);
    return h(
      "button",
      { onclick },
      h("span", { class: "kind" }, t("Page")),
      h("b", {}, t("Go to page {page}", { page: number(hit.page) })),
      h("small", {}, book.chapters[id].title),
    );
  }
  const chapter = book.chapters[hit.chapter];
  const title = hit.kind === "chapter" ? chapter.title : hit.title || chapter.title;
  const part = book.parts[chapter.part];
  return h(
    "button",
    { onclick },
    h("span", { class: "kind", "data-kind": hit.kind }, t(hit.kind[0].toUpperCase() + hit.kind.slice(1))),
    h("b", { html: title }),
    h("span", { class: "folio" }, t("p. {page}", { page: book.numbering.label(hit.chapter) })),
    h("small", { html: `${escaped(hit.kind === "chapter" ? part.title : chapter.title)}${hit.snippet && ` · ${hit.snippet}`}` }),
  );
}

const escaped = (text) => h("i", {}, text).innerHTML;
