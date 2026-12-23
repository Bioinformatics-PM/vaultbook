// Builds the text of a chapter and cuts it into pages.
// The text flows in CSS columns of fixed height: each column is a page.

import { DEPTHS, PAGE, applyLayout } from "./layout.js";
import { count, duration, h } from "./dom.js";

/**
 * A chapter as one long flow.
 * The hidden copy used to count pages goes through here too, so nothing may depend on progress
 * in a way that moves the text.
 */
export function chapterFlow(book, id, content) {
  const chapter = book.chapters[id];
  const flow = h("article", { class: "flow", html: content.html });
  const facts = [
    duration(chapter.minutes[book.depth() - 1]),
    chapter.exercises > 0 && count(chapter.exercises, "exercise"),
    `Stage ${chapter.stage}`,
  ];
  const opener = h(
    "header",
    { class: "opener" },
    h("div", { class: "number" }, String(chapter.number)),
    h("h1", {}, chapter.title),
    h("p", { class: "facts" }, facts.filter(Boolean).join(" · ")),
    chapter.objective && h("p", { html: `You will be able to ${chapter.objective}` }),
  );
  const lead = flow.querySelector(":scope > .lead");
  if (chapter.needs.length > 0) {
    const links = chapter.needs.flatMap((need) => [link(book, need), " "]);
    const needs = h("p", { class: "needs" }, h("b", {}, "You need"), ...links);
    if (lead) lead.after(needs);
    else flow.prepend(needs);
  }
  flow.prepend(opener);
  flow.append(ending(book, content), h("i", { class: "end-of-flow" }));
  applyLayout(flow);
  return flow;
}

function link(book, id) {
  const { title } = book.chapters[id];
  return h("a", { href: "#", "data-to": title, class: book.learned.has(id) ? "ref learned" : "ref" }, title);
}

function ending(book, content) {
  const leads = content.leads_to.slice(0, 6).flatMap((id, i) => [i > 0 && ", ", link(book, id)]);
  return h(
    "footer",
    { class: "ending" },
    leads.length > 0 && h("p", {}, "This chapter leads to ", ...leads, "."),
    h(
      "div",
      { class: "actions" },
      h("button", { class: "action main", "data-do": "learned" }, "I have learned this"),
      h("button", { class: "action", "data-do": "goal" }, "Make it my goal"),
    ),
  );
}

/** The table of contents of a part. */
export function contentsFlow(book, partId) {
  const part = book.parts[partId];
  const sections = part.sections.map((section, s) => {
    const chapters = book.chapters.slice(section.first, section.first + section.count);
    return h(
      "section",
      { id: `section-${s}` },
      section.title && h("h2", {}, section.title),
      section.intro && h("p", { html: section.intro }),
      h(
        "ol",
        {},
        chapters.map((chapter, i) => {
          const id = section.first + i;
          return h(
            "li",
            {},
            h(
              "a",
              { href: "#", "data-to": chapter.title },
              h("span", { class: "tick" }, book.learned.has(id) ? "✓" : ""),
              h("span", {}, chapter.title),
              h("i", { class: "dots" }),
              h("span", { class: "folio" }, book.numbering.label(id)),
            ),
          );
        }),
      ),
    );
  });
  const minutes = part.sections
    .flatMap((s) => book.chapters.slice(s.first, s.first + s.count))
    .reduce((sum, c) => sum + c.minutes[book.depth() - 1], 0);
  const chapters = part.sections.reduce((sum, s) => sum + s.count, 0);
  const opener = h(
    "header",
    { class: "opener" },
    h("div", { class: "number" }, String(partId + 1)),
    h("h1", {}, part.title),
    h("p", { class: "facts" }, `${count(chapters, "chapter")} · ${duration(minutes)} (${DEPTHS[book.depth() - 1]})`),
  );
  const intro = part.intro && h("div", { class: "box lead", html: `<p>${part.intro}</p>` });
  const flow = h("article", { class: "flow contents" }, opener, intro, ...sections, h("i", { class: "end-of-flow" }));
  applyLayout(flow);
  return flow;
}

/** Makes a flow ready to be cut: diagrams drawn, images sized, wide lines made to fit. */
export async function settle(flow) {
  await Promise.all([drawDiagrams(flow), document.fonts.ready, ...[...flow.querySelectorAll("img:not([width])")].map(loaded)]);
  // Read every width before writing any size: the browser then lays the chapter out once.
  const wide = [];
  for (const el of flow.querySelectorAll(".table > table, math")) {
    const room = roomFor(el);
    const width = el.localName === "math" ? el.getBoundingClientRect().width : el.scrollWidth;
    if (room > 0 && width > room + 1) wide.push([el, Math.max(room / width, 0.55)]);
  }
  for (const [el, ratio] of wide) el.style.fontSize = `${Math.floor(ratio * 97)}%`;
}

function roomFor(el) {
  const block = el.closest(".table, .eq, p, li, td, th, h2, h3, h4, dd, div");
  if (!block) return 0;
  const style = getComputedStyle(block);
  return block.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
}

const loaded = (image) => image.decode().catch(() => {});

export function pageCount(flow) {
  return pageOf(flow, flow.lastElementChild) + 1;
}

/** Page, from 0, on which an element starts. */
export function pageOf(flow, el) {
  const scale = flow.getBoundingClientRect().width / flow.offsetWidth || 1;
  const box = el.getClientRects()[0];
  if (!box) return 0;
  return Math.max(0, Math.floor((box.left - flow.getBoundingClientRect().left) / scale / PAGE + 0.02));
}

// Diagrams ------------------------------------------------------------------------------------------

const drawings = new Map();
let mermaid;

function loadMermaid() {
  mermaid ??= new Promise((resolve, reject) => {
    const script = h("script", { src: "vendor/mermaid.min.js", onload: resolve, onerror: reject });
    document.head.append(script);
  }).then(() => {
    window.mermaid.initialize({
      startOnLoad: false,
      securityLevel: "strict",
      theme: "base",
      fontFamily: '"Source Sans 3", sans-serif',
      themeVariables: {
        fontSize: "15px",
        primaryColor: "#e3eaf8",
        primaryBorderColor: "#7f97c4",
        primaryTextColor: "#17231e",
        secondaryColor: "#e0efe6",
        tertiaryColor: "#f4f7f5",
        lineColor: "#53635b",
        noteBkgColor: "#fbe9d3",
        noteBorderColor: "#d9a868",
      },
    });
    return window.mermaid;
  });
  return mermaid;
}

let drawn = 0;
async function drawDiagrams(flow) {
  for (const figure of flow.querySelectorAll(".diagram")) {
    const source = figure.textContent;
    if (!drawings.has(source)) {
      const id = `drawing-${++drawn}`;
      const svg = await loadMermaid()
        .then((m) => m.render(id, source))
        .then((result) => result.svg)
        .catch(() => null);
      document.getElementById(`d${id}`)?.remove();
      drawings.set(source, svg);
    }
    const svg = drawings.get(source);
    // A diagram that cannot be drawn stays readable as its source.
    if (svg) figure.innerHTML = svg;
    const drawing = figure.querySelector("svg");
    const box = drawing?.viewBox.baseVal;
    if (box?.width) {
      drawing.setAttribute("width", box.width);
      drawing.setAttribute("height", box.height);
    }
  }
}
