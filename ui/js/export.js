// The book as a PDF: chapters laid out one after the other in a view that only shows when printing
// (css/print.css). Pages have the size they have on screen, so a chapter takes the same number of
// pages, and the contents can give page numbers before anything is printed.

import { $, choice, h } from "./dom.js";
import { DEPTHS, layout } from "./layout.js";
import { chapterFlow, pageCount, settle } from "./flow.js";
import { chaptersOf, minutesOf } from "./plan.js";
import { count, duration, language, number, t } from "./i18n.js";
import { partIcon } from "./icons.js";
import { pdf } from "./backend.js";
import { showSheet } from "./sheets.js";

/** Page of the PDF. Text starts at the same place as on screen: the margin leaves room for wide blocks. */
const SHEET = `@page { size: 600px 820px; margin: 62px 34px 50px; }
@page cover { margin: 0; }`;

/** Chromium, so WebView2 on Windows, prints the pages as they were measured. Others cut them their own way. */
const EXACT = navigator.userAgent.includes("Chrome/");

/** Chapters in one file. The web view takes up to 2.5 GB of memory to write that many. */
const VOLUME = 150;

export function openExport(app) {
  const { book } = app;
  const all = book.chapters.map((_, id) => id);
  const here = app.reading();
  const left = app.path.steps.filter((id) => !book.learned.has(id));
  const inPart = (i) => ({ title: book.parts[i].title, groups: [{ title: book.parts[i].title, color: book.parts[i].color, ids: chaptersOf(book.parts[i]) }] });
  let part = here === undefined ? 0 : book.chapters[here].part;
  let depth = layout.depth;
  let solutions = true;

  const wholes = {
    chapter: here !== undefined && { label: t("This chapter"), title: book.chapters[here].title, groups: [{ title: "", ids: [here] }] },
    part: { label: t("One part") },
    path: !app.path.linear && left.length > 0 && { label: t("What is left on my path"), title: app.path.label, groups: [{ title: app.path.label, ids: left }] },
    book: { label: t("The whole book"), title: book.title, groups: book.parts.map((_, i) => inPart(i).groups[0]) },
  };
  let what = here === undefined ? "part" : "chapter";
  const job = () => ({ ...(what === "part" ? inPart(part) : wholes[what]), depth, solutions });

  const facts = (groups) => {
    const ids = groups.flatMap((g) => g.ids);
    const pages = Math.ceil((minutesOf(book, ids) * book.numbering.total) / minutesOf(book, all));
    const files = volumes({ groups }).length;
    return [
      count(ids.length, "chapter"),
      duration(minutesOf(book, ids)),
      t("about {pages}", { pages: count(pages, "page") }),
      files > 1 && count(files, "file"),
    ]
      .filter(Boolean)
      .join(", ");
  };
  const row = ([name, { label, title, groups }]) =>
    h(
      "label",
      {},
      h("input", { type: "radio", name: "what", checked: what === name, onchange: () => ((what = name), draw()) }),
      h("b", {}, label),
      name === "part"
        ? h(
            "select",
            { "aria-label": label, onchange: (event) => ((part = Number(event.target.value)), (what = "part"), draw()) },
            book.parts.map((p, i) => h("option", { value: i, selected: i === part }, p.title)),
          )
        : name !== "book" && h("span", {}, title),
      h("small", {}, facts(groups ?? inPart(part).groups)),
    );
  const content = h("div", { class: "inside export" });
  const draw = () =>
    content.replaceChildren(
      h("h2", {}, t("Save as PDF")),
      h("div", { class: "rows" }, Object.entries(wholes).filter(([, whole]) => whole).map(row)),
      h("h3", {}, t("Reading depth")),
      choice(t("Reading depth"), DEPTHS.map((label, i) => [i + 1, t(label)]), depth, (value) => ((depth = value), draw())),
      h("label", { class: "tick" }, h("input", { type: "checkbox", checked: solutions, onchange: (event) => (solutions = event.target.checked) }), t("With the solutions of the exercises")),
      h("button", { class: "action main", onclick: () => run(app, job(), content) }, t("Make the PDF")),
    );
  draw();
  showSheet(content);
}

/** Cuts a job into files, along the parts of the book when they are small enough. */
export function volumes(job) {
  const files = [];
  let room = 0;
  for (const group of job.groups) {
    for (let from = 0; from < group.ids.length; from += VOLUME) {
      const piece = { ...group, ids: group.ids.slice(from, from + VOLUME) };
      if (piece.ids.length > room) {
        files.push([]);
        room = VOLUME;
      }
      files.at(-1).push(piece);
      room -= piece.ids.length;
    }
  }
  if (files.length < 2) return [{ ...job, volume: "" }];
  return files.map((groups, i) => {
    const part = groups.length === 1 && groups[0].title !== job.title && groups[0].title;
    const title = part || t("{title}, volume {n}", { title: job.title, n: i + 1 });
    return { ...job, groups, title, volume: [i + 1, part].filter(Boolean).join(" ") };
  });
}

/** Lays the pages out, saves them, and says how it goes in `content`. */
async function run(app, job, content) {
  if (!(await pdf.choose(`${job.title}.pdf`))) return;
  const files = volumes(job);
  const total = job.groups.flatMap((g) => g.ids).length;
  const bar = h("i");
  const status = h("p", { role: "status" });
  const closed = new AbortController();
  $("sheet").addEventListener("close", () => closed.abort(), { once: true });
  let before = 0;
  const progress = (done) => {
    status.textContent = t("Laying out chapter {done} of {total}", { done: number(before + done), total: number(total) });
    bar.style.width = `${(100 * (before + done)) / total}%`;
  };
  try {
    let saved;
    for (const [i, file] of files.entries()) {
      content.replaceChildren(h("h2", {}, file.title), h("div", { class: "meter" }, bar), status);
      const pages = await layOut(app, file, progress, closed.signal);
      if (closed.signal.aborted) return;
      status.textContent = t("Writing {pages}. The window may stop answering for a moment.", { pages: count(pages, "page") });
      // Let the sentence above appear first.
      await new Promise((resolve) => setTimeout(resolve, 60));
      saved = await pdf.save(file.volume);
      if (!saved) await printed(content, files[i + 1], closed.signal);
      if (closed.signal.aborted) return;
      before += file.groups.flatMap((g) => g.ids).length;
    }
    if (!saved) return $("sheet").close();
    const several = files.length > 1;
    content.replaceChildren(
      h("h2", {}, several ? t("Your files are ready") : t("Your PDF is ready")),
      h("p", {}, t("Saved in {file}", { file: several ? saved.replace(/[\\/][^\\/]*$/, "") : saved })),
      h("button", { class: "action main", onclick: () => pdf.open(several) }, several ? t("Open the folder") : t("Open the PDF")),
    );
  } catch (error) {
    content.replaceChildren(h("h2", {}, t("The PDF could not be made")), h("p", {}, String(error)));
  } finally {
    clear();
  }
}

/** The print window of the system is open and reads the pages: keep them until the reader goes on. */
function printed(content, next, signal) {
  return new Promise((resolve) => {
    signal.addEventListener("abort", resolve, { once: true });
    content.replaceChildren(
      h("h2", {}, t("One step left")),
      h("p", {}, t("Choose “Save as PDF” in the print window.")),
      h("button", { class: "action main", onclick: resolve }, next ? t("Next file: {title}", { title: next.title }) : t("Done")),
    );
  });
}

const clear = () => {
  $("print").replaceChildren();
  $("print-pages")?.remove();
};

/** Fills the print view and returns its number of pages. */
export async function layOut(app, job, onprogress = () => {}, signal = undefined) {
  const { book } = app;
  const press = $("press");
  const print = $("print");
  const before = { format: layout.format, depth: layout.depth };
  app.exporting = true;
  await book.numbering.hold();
  clear();
  const measure = async (flow) => {
    press.replaceChildren(flow);
    await settle(flow);
    return pageCount(flow);
  };
  try {
    Object.assign(layout, { format: "tall", depth: job.depth });
    press.style.setProperty("--page-height", "820px");
    const ids = job.groups.flatMap((g) => g.ids);
    const starts = new Map();
    const styles = [SHEET];
    let pages = 0;
    for (const id of ids) {
      if (signal?.aborted) return 0;
      const flow = chapterFlow(book, id, await book.call("chapter", { id }));
      prepare(flow, job);
      starts.set(id, pages + 1);
      pages += await measure(flow);
      name(flow, id, book.parts[book.chapters[id].part].color);
      styles.push(running(book, id));
      print.append(flow);
      onprogress(starts.size);
    }
    connect(book, print, starts);
    // A chapter alone needs neither cover nor contents.
    if (ids.length > 1) {
      const front = 1 + (await measure(contents(book, job.groups, starts, 0)));
      print.prepend(cover(book, job), contents(book, job.groups, starts, front));
      pages += front;
    }
    document.head.append(h("style", { id: "print-pages" }, styles.join("\n")));
    return pages;
  } finally {
    Object.assign(layout, before);
    press.style.removeProperty("--page-height");
    press.replaceChildren();
    app.exporting = false;
    book.numbering.resume();
    app.resized();
  }
}

/** Leaves out what only works on screen, and puts the solutions at the end of the chapter. */
function prepare(flow, { depth, solutions }) {
  for (const section of flow.querySelectorAll("[data-depth]")) if (Number(section.dataset.depth) > depth) section.remove();
  if (layout.maths === "fluent") for (const box of flow.querySelectorAll(".plain")) box.remove();
  const answers = [...flow.querySelectorAll(".exercise")].flatMap((box) => {
    const answer = box.querySelector("template");
    if (!answer) return [];
    const copy = answer.content.cloneNode(true);
    answer.remove();
    return [h("div", { class: "answer" }, h("h4", {}, t("Exercise {n}", { n: box.dataset.ex })), copy)];
  });
  const end = flow.querySelector(".ending");
  end.querySelector(".actions").remove();
  if (solutions && answers.length > 0) end.before(h("section", { class: "solutions" }, h("h2", {}, t("Solutions")), ...answers));
  if (end.childElementCount === 0) end.remove();
  for (const button of flow.querySelectorAll("button")) button.remove();
}

/** Makes the ids of a chapter its own: all chapters end up in the same page. */
function name(flow, id, color) {
  flow.id = `c${id}`;
  flow.style.setProperty("--part", color);
  flow.style.setProperty("page", `c${id}`);
  for (const el of flow.querySelectorAll("[id]")) if (!el.closest("svg")) el.id = `c${id}-${el.id}`;
  for (const link of flow.querySelectorAll('a[href^="#"]')) {
    if (!link.dataset.to && link.getAttribute("href").length > 1) link.href = `#c${id}-${link.getAttribute("href").slice(1)}`;
  }
}

/** Links between chapters. A chapter that is not in the PDF is only named. */
function connect(book, print, starts) {
  for (const link of print.querySelectorAll("a[data-to], a[data-part]")) {
    const id = book.byTitle.get(link.dataset.to);
    const exact = `c${id}-${link.dataset.at}`;
    if (!starts.has(id)) link.removeAttribute("href");
    else link.href = `#${link.dataset.at && document.getElementById(exact) ? exact : `c${id}`}`;
  }
}

/** Head and foot of the pages of a chapter. */
function running(book, id) {
  const chapter = book.chapters[id];
  const part = book.parts[chapter.part];
  const place = [part.title, part.sections[chapter.section].title].filter(Boolean).join(", ");
  const box = (where, text, align) =>
    `@${where} { content: ${text}; padding: 0 20px; color: #53635b; font: 600 12px "Source Sans 3"; text-align: ${align}; white-space: nowrap; }`;
  return `@page c${id} { ${box("top-left", JSON.stringify(place), "left")} ${box("top-right", JSON.stringify(chapter.title), "right")} ${box("bottom-center", "counter(page)", "center")} }`;
}

function cover(book, { title, groups }) {
  const colors = groups.map((g) => g.color).filter(Boolean);
  const date = new Date().toLocaleDateString(language, { year: "numeric", month: "long", day: "numeric" });
  const ids = groups.flatMap((g) => g.ids);
  const parts = [...new Set(ids.map((id) => book.chapters[id].part))].map((i) => book.parts[i]);
  return h(
    "section",
    { class: "cover-page", style: colors.length === 1 && `--part:${colors[0]}` },
    h("div", { class: "tiles" }, parts.slice(0, 9).map((part) => h("i", { style: `--tab:${part.color}` }, partIcon(part)))),
    title !== book.title && h("p", {}, book.title),
    h("h1", {}, title),
    h("p", {}, `${count(ids.length, "chapter")}, ${date}`),
  );
}

function contents(book, groups, starts, front) {
  const list = groups.map((group) => [
    group.title && h("h2", { style: group.color && `--part:${group.color}` }, group.title),
    h(
      "ol",
      {},
      group.ids.map((id) =>
        h("li", {}, h("a", { href: `#c${id}` }, h("span", {}, book.chapters[id].title), EXACT && h("i", { class: "dots" }), EXACT && h("span", { class: "folio" }, number(front + starts.get(id))))),
      ),
    ),
  ]);
  const flow = h("article", { class: "flow contents listing" }, h("h1", {}, t("Contents")), ...list.flat());
  flow.dataset.show = 3;
  return flow;
}
