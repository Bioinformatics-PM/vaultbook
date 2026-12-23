// The path on the right: what to learn next, what is learned, what to review.

import { $, count, duration, h, inDays, today } from "./dom.js";

let shown;

export function drawPanel(app) {
  const { book, path } = app;
  const list = path.steps;
  const learned = list.filter((id) => book.learned.has(id));
  const left = list.filter((id) => !book.learned.has(id));
  const minutes = left.reduce((sum, id) => sum + book.chapters[id].minutes[book.depth() - 1], 0);
  const percent = list.length > 0 ? (100 * learned.length) / list.length : 0;

  const panel = $("path");
  const scroll = panel.querySelector(".steps")?.scrollTop ?? 0;
  const known = panel.querySelector("details")?.open ?? false;
  const steps = h("ol", { class: "steps" });
  if (learned.length > 0 && !path.linear) {
    const fold = h("details", { open: known }, h("summary", { class: "fold" }, `${learned.length} learned`));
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
        left.length > 0 ? `${count(left.length, "chapter")} to go, ${duration(minutes)}. ` : "All learned. ",
        h("button", { class: "change", onclick: () => app.showPlan() }, "Change goal"),
      ),
      h("div", { class: "meter" }, h("i", { style: `width:${percent}%` })),
      h("p", {}, `${learned.length} of ${list.length} learned`),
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
    here ? "You are here" : duration(chapter.minutes[book.depth() - 1]),
    chapter.exercises > 0 && count(chapter.exercises, "exercise"),
    `page ${book.numbering.label(id)}`,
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
        "aria-label": `I know ${chapter.title}`,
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
    return [h("div", { class: "review" }, h("h3", {}, "To review"), h("p", {}, `Next exercise ${inDays(next.due - today())}.`))];
  }
  const more = due.length - 4;
  const box = h(
    "div",
    { class: "review" },
    h("h3", {}, "To review today"),
    due.slice(0, 4).map((r) =>
      h(
        "button",
        { onclick: () => app.openChapter(r.id, { anchor: `ex-${r.exercise}` }) },
        `${app.book.chapters[r.id].title}, exercise ${r.exercise}`,
      ),
    ),
    more > 0 && h("p", {}, `and ${more} more`),
  );
  return [box];
}
