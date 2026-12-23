// What opens on top of the book: a solution, a formula taken apart, a drawing, a source.
// Nothing is unfolded inside the page itself, so page numbers never move.

import { $, h, inDays, toast, today } from "./dom.js";
import { applyLayout } from "./layout.js";
import { call } from "./backend.js";
import { settle } from "./flow.js";

function show(content, wide = false) {
  const dialog = $("sheet");
  dialog.classList.toggle("wide", wide);
  dialog.replaceChildren(h("button", { class: "close", onclick: () => dialog.close() }, "Close"), content);
  dialog.onclick = (event) => event.target === dialog && dialog.close();
  if (!dialog.open) dialog.showModal();
  dialog.scrollTop = 0;
}

export function openSolution(app, box) {
  const exercise = Number(box.dataset.ex);
  const { id } = app.open;
  const statement = box.cloneNode(true);
  statement.querySelector(".show").remove();
  statement.querySelector("template").remove();
  statement.removeAttribute("id");
  statement.removeAttribute("data-status");
  statement.classList.remove("found");
  const solution = h("div", { class: "box" }, h("h4", {}, "Solution"), box.querySelector("template").content.cloneNode(true));
  const flow = h("article", { class: "flow" }, statement, solution);
  applyLayout(flow);
  flow.dataset.show = 3;

  const grade = async (value) => {
    const due = await call("grade", { id, exercise, grade: value, today: today() });
    $("sheet").close();
    toast(`You will see it again ${inDays(due - today())}.`);
    await app.loadReviews();
  };
  const grades = h(
    "div",
    { class: "grades" },
    h("p", {}, "How did it go?"),
    h("button", { class: "action", onclick: () => grade("missed") }, "Missed it"),
    h("button", { class: "action", onclick: () => grade("hard") }, "Hard"),
    h("button", { class: "action", onclick: () => grade("good") }, "Got it"),
  );
  show(h("div", { class: "inside" }, flow, grades));
  settle(flow);
}

export async function openFormula(app, tex) {
  const { html, symbols } = await call("explain", { tex });
  const rows = symbols.flatMap((s) => [
    h("dt", {}, s.sign),
    h(
      "dd",
      {},
      h("b", {}, s.name),
      `: ${s.meaning} `,
      s.id !== null &&
        h(
          "button",
          {
            onclick: () => {
              $("sheet").close();
              app.openChapter(s.id);
            },
          },
          `${app.book.chapters[s.id].title}, page ${app.book.numbering.label(s.id)}`,
        ),
    ),
  ]);
  show(
    h(
      "div",
      { class: "inside" },
      h("h2", { style: "margin:0" }, "Symbol by symbol"),
      h("div", { class: "formula", html }),
      rows.length > 0 ? h("dl", {}, ...rows) : h("p", {}, "Only letters and ordinary operations here: the text around the formula says what each letter stands for."),
    ),
  );
}

export function openDrawing(figure) {
  const drawing = figure.querySelector("img, svg").cloneNode(true);
  show(h("figure", { class: "drawing", style: "margin:0" }, drawing), true);
}

/** Shows a source next to its number in the text. */
export function openNote(app, link) {
  const source = app.reader.flow.querySelector(link.getAttribute("href"));
  if (!source) return;
  const note = $("note");
  note.innerHTML = source.innerHTML;
  note.showPopover();
  const at = link.getBoundingClientRect();
  const { offsetWidth: width, offsetHeight: height } = note;
  const above = at.top > height + 20;
  note.style.left = `${Math.min(Math.max(12, at.left - width / 2), innerWidth - width - 12)}px`;
  note.style.top = `${above ? at.top - height - 8 : at.bottom + 8}px`;
}

