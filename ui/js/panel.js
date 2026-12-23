// The path on the right: what to learn next, what is learned, what to review.

import { $, h, meter, today } from "./dom.js";
import { count, duration, inDays, number, t } from "./i18n.js";

let shown;

export function drawPanel(app) {
  const { book, path } = app;
  const list = path.steps;
  const learned = list.filter((id) => book.learned.has(id));
  const left = list.filter((id) => !book.learned.has(id));
  const minutes = left.reduce((sum, id) => sum + book.chapters[id].minutes[book.depth() - 1], 0);

  const panel = $("path");
  const scroll = panel.querySelector(".steps")?.scrollTop ?? 0;
  const known = panel.querySelector("details")?.open ?? false;
  const steps = h("ol", { class: "steps" });
  if (learned.length > 0 && !path.linear) {
    const fold = h("details", { open: known }, h("summary", { class: "fold" }, t("{done} learned", { done: number(learned.length) })));
    fold.append(h("ol", { class: "steps" }, learned.map((id) => step(app, id))));
    steps.append(h("li", { style: "display:block" }, fold));
  }
  steps.append(...(path.linear ? list : left).map((id) => step(app, id)));

  panel.replaceChildren(
    h(
      "div",
      { class: "path-head" },
      h("h2", {}, path.label),
      h(
        "p",
        {},
        left.length > 0 ? t("{chapters} to go, {time}.", { chapters: count(left.length, "chapter"), time: duration(minutes) }) : t("All learned."),
        " ",
        h("button", { class: "change", onclick: () => app.showPlan() }, t("Change goal")),
      ),
      meter(learned.length, list.length),
      h("p", {}, t("{done} of {total} learned", { done: number(learned.length), total: number(list.length) })),
    ),
    steps,
    ...review(app),
  );
  steps.scrollTop = scroll;
  // Opening a chapter brings its line into view; ticking boxes leaves the list where it is.
  if (app.open?.id !== shown) steps.querySelector(".now")?.scrollIntoView({ block: "center" });
  shown = app.open?.id;
}

/** One line of a path: a box to tick, and the chapter. */
export function step(app, id) {
  const { book } = app;
  const chapter = book.chapters[id];
  const learned = book.learned.has(id);
  const here = app.open?.id === id;
  const facts = [
    here ? t("You are here") : duration(chapter.minutes[book.depth() - 1]),
    chapter.exercises > 0 && count(chapter.exercises, "exercise"),
    t("page {page}", { page: book.numbering.label(id) }),
  ];
  return h(
    "li",
    { class: `${learned ? "learned" : ""} ${here ? "now" : ""}`, "aria-current": here && "true" },
    h(
      "label",
      {},
      h("input", {
        type: "checkbox",
        checked: learned,
        "aria-label": t("I know {chapter}", { chapter: chapter.title }),
        onchange: (event) => app.setLearned(id, event.target.checked),
      }),
    ),
    h(
      "button",
      { onclick: () => app.openChapter(id) },
      h("b", {}, chapter.title),
      h("small", {}, facts.filter(Boolean).join(", ")),
    ),
  );
}

function review(app) {
  const due = app.reviews.filter((r) => r.due <= today());
  if (due.length === 0) {
    const next = app.reviews[0];
    if (!next) return [];
    return [h("div", { class: "review" }, h("h3", {}, t("To review")), h("p", {}, t("Next exercise {when}.", { when: inDays(next.due - today()) })))];
  }
  const more = due.length - 4;
  const box = h(
    "div",
    { class: "review" },
    h("h3", {}, t("To review today")),
    due.slice(0, 4).map((r) =>
      h(
        "button",
        { onclick: () => app.openChapter(r.id, { anchor: `ex-${r.exercise}` }) },
        `${app.book.chapters[r.id].title}, ${t("exercise {n}", { n: r.exercise })}`,
      ),
    ),
    more > 0 && h("p", {}, t("and {more} more", { more })),
  );
  return [box];
}
