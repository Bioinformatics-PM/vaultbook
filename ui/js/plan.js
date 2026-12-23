// The first screen: the parts of the book on a shelf, and a goal to choose.

import { count, duration, h } from "./dom.js";
import { step } from "./panel.js";

export async function planView(app) {
  const { book } = app;
  const depth = book.depth() - 1;
  const all = book.chapters.map((_, id) => id);
  const minutesOf = (ids) => ids.reduce((sum, id) => sum + book.chapters[id].minutes[depth], 0);

  const last = app.settings.place;
  const lastId = last ? book.byTitle.get(last.chapter) : undefined;
  const header = h(
    "header",
    {},
    h("h1", {}, `${words(book.parts.length)} part${book.parts.length > 1 ? "s" : ""}, one book`),
    h(
      "p",
      {},
      `${count(book.chapters.length, "chapter")}, ${count(book.chapters.reduce((s, c) => s + c.exercises, 0), "exercise")}, `,
      `about ${duration(minutesOf(all))} of reading. Open any part, or pick a goal and the book works out the order.`,
    ),
    lastId !== undefined &&
      h("button", { class: "action main", onclick: () => app.openChapter(lastId, { block: last.block }) }, `Continue ${last.chapter}`),
  );

  const partMinutes = book.parts.map((part) =>
    minutesOf(part.sections.flatMap((s) => all.slice(s.first, s.first + s.count))),
  );
  const longest = Math.max(...partMinutes);
  const shelf = h(
    "div",
    { class: "shelf" },
    book.parts.map((part, i) =>
      h(
        "button",
        {
          onclick: () => app.openPart(i),
          style: `--tab:${part.color}; flex:${Math.max(partMinutes[i] / longest, 0.42)} 1 0; height:${196 + ((i * 37) % 5) * 10}px`,
        },
        h("b", {}, part.title),
        h("span", {}, count(part.sections.reduce((s, x) => s + x.count, 0), "chapter"), h("br"), duration(partMinutes[i])),
      ),
    ),
  );

  const choices = [
    ...book.goals.map((g) => ({ label: g.label, goal: g.id })),
    { label: "Everything, foundations first", goal: "all" },
    { label: "Front to back", goal: null },
  ];
  const mine = app.goal;
  if (typeof mine === "number" && !choices.some((c) => c.goal === mine)) {
    choices.unshift({ label: book.chapters[mine].title, goal: mine });
  }
  const paths = await Promise.all(choices.map((c) => app.pathTo(c.goal, c.label)));
  const list = h("div", { class: "goal-list" });
  const card = h("div", { class: "goal-card" });

  const select = async (index) => {
    [...list.children].forEach((button, i) => button.setAttribute("aria-pressed", String(i === index)));
    const path = paths[index];
    const left = path.steps.filter((id) => !book.learned.has(id));
    const steps = h("ol", { class: "steps" }, left.slice(0, 400).map((id) => step(app, id)));
    card.replaceChildren(
      h("h2", {}, path.label),
      h("p", {}, left.length > 0 ? "Tick what you already know: what it relied on leaves the path too." : "You have learned all of it."),
      steps,
      h("button", { class: "action main", onclick: () => app.follow(path) }, left.length > 0 ? "Start this path" : "Open the book"),
    );
  };
  paths.forEach((path, i) => {
    const left = path.steps.filter((id) => !book.learned.has(id));
    list.append(
      h(
        "button",
        { onclick: () => select(i), "aria-pressed": "false" },
        path.label,
        h("span", {}, `${count(left.length, "chapter")}, ${duration(minutesOf(left))}`),
      ),
    );
  });
  const wanted = app.planned !== undefined ? app.planned : app.settings.goal === undefined ? choices[0].goal : mine;
  const current = Math.max(0, choices.findIndex((c) => c.goal === wanted));
  select(current);
  // Ticking a chapter redraws the plan: stay on the same goal.
  list.addEventListener("click", () => {
    app.planned = choices[[...list.children].findIndex((b) => b.getAttribute("aria-pressed") === "true")]?.goal;
  });

  return h(
    "div",
    { class: "plan" },
    header,
    shelf,
    h("div", { class: "goals" }, h("section", {}, h("h2", {}, "What do you want to be able to do?"), list), card),
  );
}

const words = (n) => ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten"][n] ?? String(n);
