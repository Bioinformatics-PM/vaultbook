// The settings: all of them in a dialog, and the ones about the page in the "Aa" menu.

import { $, choice, h } from "./dom.js";
import { DEPTHS, SIZES, layout } from "./layout.js";
import { LANGUAGES, language, t } from "./i18n.js";
import { openLink } from "./backend.js";
import { showSheet } from "./sheets.js";

const RELEASES = "https://github.com/Bioinformatics-PM/vaultbook/releases";

export const PAPERS = [
  ["day", "White paper", "#fcfdfc"],
  ["sepia", "Sepia paper", "#ecd9b0"],
  ["night", "Night", "#17201d"],
];

/** `then` is called after a choice, to show it. */
export function papers(app, then = () => {}) {
  const options = PAPERS.map(([name, label, color]) => [name, h("i", { style: `background:${color}` }), t(label)]);
  const group = choice(t("Paper"), options, app.theme, (name) => {
    app.changePaper(name);
    then();
  });
  group.className = "papers";
  for (const button of group.children) button.setAttribute("aria-label", button.title);
  return group;
}

export function depths(app, then = () => {}) {
  return choice(t("Reading depth"), DEPTHS.map((label, i) => [i + 1, t(label)]), layout.depth, (depth) => {
    app.setDepth(depth);
    then();
  });
}

/** Controls that cut the pages again. `redraw` shows the new choice. */
function page(app, redraw) {
  const pick = (key) => (value) => {
    app.changeLayout(key, value);
    redraw();
  };
  const help = layout.maths === "rusty" ? "Formulas come with words. Click one to take it apart." : "Formulas stand alone. A click still explains them.";
  return [
    h("h3", {}, t("Text size")),
    choice(t("Text size"), SIZES.map((s, i) => [i, s.label]), layout.size, pick("size")),
    h("h3", {}, t("My maths")),
    choice(t("My maths"), [["rusty", t("Rusty")], ["fluent", t("Fluent")]], layout.maths, pick("maths")),
    h("p", {}, t(help)),
  ];
}

export function openPageMenu(app, button) {
  const menu = $("menu");
  const draw = () => menu.replaceChildren(...page(app, draw));
  draw();
  menu.showPopover();
  const at = button.getBoundingClientRect();
  menu.style.left = `${at.right - menu.offsetWidth}px`;
  menu.style.top = `${at.bottom + 8}px`;
}

export function openSettings(app) {
  const content = h("div", { class: "inside settings" });
  const draw = () =>
    content.replaceChildren(
      h("h2", {}, t("Settings")),
      h("h3", {}, t("Language")),
      choice(t("Language"), LANGUAGES, language, (name) => {
        app.changeLanguage(name);
        draw();
      }),
      h("p", {}, t("Of the program. The books stay in the language they are written in.")),
      h("h3", {}, t("Paper")),
      papers(app, draw),
      ...page(app, draw),
      h("h3", {}, t("Reading depth")),
      depths(app, draw),
      h("p", {}, t("The same chapters with fewer or more sections.")),
      h(
        "footer",
        {},
        `Vaultbook ${app.shelf.version}`,
        h("button", { class: "link", onclick: () => openLink(RELEASES) }, t("Look for a new version")),
      ),
    );
  draw();
  showSheet(content);
}
