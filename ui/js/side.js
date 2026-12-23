// The menu on the left of the home page and of the page of a book.

import { $, choice, h } from "./dom.js";
import { LANGUAGES, language, percent, t } from "./i18n.js";
import { icon } from "./icons.js";
import { openExport } from "./export.js";
import { openSearch } from "./search.js";
import { openSettings } from "./settings.js";

/** The icon of the program: an open book with its tabs. */
const LOGO = `<svg viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="#1b6b45"/>
<path d="M24 9h3v3.6h-3z" fill="#ef8a3c"/><path d="M24 13.4h3V17h-3z" fill="#4f7df0"/><path d="M24 17.8h3v3.6h-3z" fill="#e5484d"/>
<path d="M16 9.6C13.800 7.900 10.400 7.400 6.500 7.600v14.800c3.900-.2 7.300.3 9.500 2 2.200-1.700 5.300-2.200 8.500-2V7.600c-3.200-.2-6.300.3-8.500 2z" fill="#fff"/>
<path d="M16 9.600v14.800" stroke="#b9cfc3"/><path d="M9 12.200c1.700 0 3 .2 4.400.7M9 15.700c1.700 0 3 .2 4.400.7M18.600 12.900c1.400-.5 2.300-.7 3.600-.7M18.600 16.400c1.400-.5 2.300-.7 3.600-.7" stroke="#86ab97" stroke-width="1.500" stroke-linecap="round" fill="none"/></svg>`;

export function drawSide(app) {
  const { shelf, book } = app;
  const view = document.body.dataset.view;
  const item = (name, label, onclick, props = {}) => h("button", { class: "item", onclick, ...props }, icon(name), h("span", {}, label));

  $("side").replaceChildren(
    logo(app),
    h("button", { class: "find", onclick: () => openSearch(app), disabled: !book }, icon("search"), h("span", {}, t("Search")), h("kbd", {}, "/")),
    h(
      "div",
      { class: "items" },
      item("home", t("Home"), () => app.showHome(), { "aria-current": view === "home" && "page" }),
      item("pdf", t("Save as PDF"), () => openExport(app), { disabled: !book }),
      item("settings", t("Settings"), () => openSettings(app)),
    ),
    h("h2", {}, t("My books")),
    h(
      "div",
      { class: "items shelf" },
      shelf.books.map((entry) => {
        return h(
          "button",
          {
            class: "item",
            title: entry.title,
            disabled: entry.missing,
            "aria-current": view === "plan" && book?.id === entry.id && "page",
            onclick: () => app.showBook(entry.id),
          },
          h("i", { class: "spine", style: `--tab:${entry.colors[0]}` }),
          h("span", {}, entry.title),
          h("small", {}, entry.chapters > 0 ? percent(entry.learned / entry.chapters) : ""),
        );
      }),
      item("plus", t("Add a book"), () => app.addBook(), { class: "item add" }),
    ),
    h("footer", {}, choice(t("Language"), LANGUAGES.map(([name, label]) => [name, name.toUpperCase(), label]), language, (name) => app.changeLanguage(name))),
  );
}

export function logo(app) {
  return h(
    "button",
    { class: "logo", onclick: () => app.showHome(), title: t("Home") },
    h("span", { "aria-hidden": "true", html: LOGO }),
    h("b", {}, "Vaultbook"),
  );
}
