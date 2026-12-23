// The page of a book: its parts, and a goal to choose.

import { h, meter } from "./dom.js";
import { count, duration, number, t } from "./i18n.js";
import { partIcon } from "./icons.js";
import { openExport } from "./export.js";
import { step } from "./panel.js";

export const minutesOf = (book, ids) => ids.reduce((sum, id) => sum + book.chapters[id].minutes[book.depth() - 1], 0);

/** Ids of the chapters of a part, in reading order. */
export const chaptersOf = (part) => part.sections.flatMap((s) => Array.from({ length: s.count }, (_, i) => s.first + i));

export function partProgress(book, part) {
  const ids = chaptersOf(book.parts[part]);
  return { ids, total: ids.length, learned: ids.filter((id) => book.learned.has(id)).length };
}

export async function planView(app) {
  const { book } = app;
  const all = book.chapters.map((_, id) => id);
  const exercises = book.chapters.reduce((sum, c) => sum + c.exercises, 0);
  const last = app.lastChapter();
  const header = h(
    "header",
    {},
    h("div", {}, h("h1", {}, book.title), h("p", {}, [count(all.length, "chapter"), count(exercises, "exercise"), duration(minutesOf(book, all))].join(" · "))),
    h(
      "div",
      { class: "actions" },
      h("button", { class: "action", onclick: () => openExport(app) }, t("Save as PDF")),
      last === undefined
        ? h("button", { class: "action main", onclick: () => app.openChapter(0) }, t("Start at page 1"))
        : h("button", { class: "action main", title: book.chapters[last].title, onclick: () => app.resume() }, t("Continue reading")),
    ),
  );

  const parts = h(
    "div",
    { class: "parts" },
    book.parts.map((part, i) => {
      const { ids, total, learned } = partProgress(book, i);
      return h(
        "button",
        { style: `--tab:${part.color}`, onclick: () => app.openPart(i) },
        partIcon(part),
        h("b", {}, part.title),
        h("span", {}, `${count(total, "chapter")}, ${duration(minutesOf(book, ids))}`),
        meter(learned, total),
        h("small", {}, t("{done} learned", { done: number(learned) })),
      );
    }),
  );

  return h("div", { class: "plan page" }, header, parts, await goals(app));
}

async function goals(app) {
  const { book } = app;
  const choices = [
    ...book.goals.map((g) => ({ label: g.label, goal: g.id })),
    { label: t("Everything, foundations first"), goal: "all" },
    { label: t("Front to back"), goal: null },
  ];
  const mine = app.goal;
  if (typeof mine === "number" && !choices.some((c) => c.goal === mine)) {
    choices.unshift({ label: book.chapters[mine].title, goal: mine });
  }
  const paths = await Promise.all(choices.map((c) => app.pathTo(c.goal, c.label)));
  const list = h("div", { class: "goal-list" });
  const card = h("div", { class: "goal-card card" });

  const select = (index) => {
    [...list.children].forEach((button, i) => button.setAttribute("aria-pressed", String(i === index)));
    const path = paths[index];
    const left = path.steps.filter((id) => !book.learned.has(id));
    card.replaceChildren(
      h("h2", {}, path.label),
      h("p", {}, left.length > 0 ? t("Tick what you already know: what it relied on leaves the path too.") : t("You have learned all of it.")),
      h("ol", { class: "steps" }, left.slice(0, 400).map((id) => step(app, id))),
      h("button", { class: "action main", onclick: () => app.follow(path) }, left.length > 0 ? t("Start this path") : t("Open the book")),
    );
  };
  paths.forEach((path, i) => {
    const left = path.steps.filter((id) => !book.learned.has(id));
    // Ticking a chapter redraws the page: stay on the same goal.
    const pick = () => {
      app.planned = choices[i].goal;
      select(i);
    };
    list.append(h("button", { onclick: pick }, path.label, h("span", {}, `${count(left.length, "chapter")}, ${duration(minutesOf(book, left))}`)));
  });
  const wanted = app.planned !== undefined ? app.planned : app.settings.goal === undefined ? choices[0].goal : mine;
  select(Math.max(0, choices.findIndex((c) => c.goal === wanted)));
  return h("div", { class: "goals" }, h("section", {}, h("h2", {}, t("What do you want to be able to do?")), list), card);
}
