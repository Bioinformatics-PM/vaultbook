// Builds the text of a chapter and cuts it into pages.
// The text flows in CSS columns of fixed height: each column is a page.

import { COLUMN, DEPTHS, PAGE, applyLayout, pageHeight } from "./layout.js";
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
  // Twice for tables: their spacing does not shrink with the letters.
  shrink(flow.querySelectorAll(".table > table, math"));
  shrink(flow.querySelectorAll(".table > table[style]"));
  keepTitlesWithText(flow);
}

/** A title never ends a page. Chromium does it from the style sheet, WebKit does not. */
function keepTitlesWithText(flow) {
  for (const title of flow.querySelectorAll("section > :is(h2, h3, h4)")) {
    const text = title.nextElementSibling;
    if (!text || pageOf(flow, text) === pageOf(flow, title)) continue;
    // Two titles in a row move together.
    const first = title.previousElementSibling?.matches("h2, h3") ? title.previousElementSibling : title;
    first.style.breakBefore = "column";
  }
}

/** Makes the letters of what is wider than its column smaller. */
function shrink(elements) {
  // Read every width before writing any size: the browser then lays the chapter out once.
  const wide = [];
  for (const el of elements) {
    const room = roomFor(el);
    const width = el.localName === "math" ? el.getBoundingClientRect().width : el.scrollWidth;
    if (room > 0 && width > room + 1) wide.push([el, room / width]);
  }
  for (const [el, ratio] of wide) {
    const size = (parseFloat(el.style.fontSize) || 100) * ratio * 0.98;
    el.style.fontSize = `${Math.max(Math.floor(size), 50)}%`;
  }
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
      flowchart: { nodeSpacing: 26, rankSpacing: 34, padding: 10, wrappingWidth: 150 },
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

/** Scale of a diagram in a given share of the page height. */
const scaleIn = (height, d) => Math.min(1, (COLUMN + 40) / d.width, height / d.height);
const inText = (d) => scaleIn(0.56 * pageHeight(), d);
const onPlate = (d) => scaleIn(pageHeight() - 116, d);

/** Whether a diagram needs a page of its own to be readable. */
const isPlate = (d) => inText(d) < 0.7 && onPlate(d) > 1.1 * inText(d);
const scale = (d) => (isPlate(d) ? onPlate(d) : inText(d));

let drawn = 0;

/** SVG of a diagram, or null if it cannot be drawn. */
async function draw(source) {
  const render = async (text) => {
    const id = `drawing-${++drawn}`;
    try {
      const { svg } = await (await loadMermaid()).render(id, text);
      const [, , width, height] = /viewBox="([^"]+)"/.exec(svg)?.[1].split(" ").map(Number) ?? [];
      return { svg, width, height };
    } catch {
      document.getElementById(`d${id}`)?.remove();
      return null;
    }
  };
  const first = await render(source);
  // A long chain drawn across the page, or a wide tree drawn down it, is too small to read: try the other way.
  const turned = source.replace(/^(\s*(?:flowchart|graph)\s+)(LR|TB|TD)\b/, (_, start, way) => start + (way === "LR" ? "TB" : "LR"));
  if (!first || turned === source || scale(first) > 0.8) return first?.svg ?? null;
  const second = await render(turned);
  return second && scale(second) > scale(first) ? second.svg : first.svg;
}

async function drawDiagrams(flow) {
  for (const figure of flow.querySelectorAll(".diagram")) {
    const source = figure.textContent;
    if (!drawings.has(source)) drawings.set(source, await draw(source));
    const svg = drawings.get(source);
    // A diagram that cannot be drawn stays readable as its source.
    if (svg) figure.innerHTML = svg;
    const drawing = figure.querySelector("svg");
    const box = drawing?.viewBox.baseVal;
    if (box?.width) {
      drawing.setAttribute("width", box.width);
      drawing.setAttribute("height", box.height);
      figure.classList.toggle("plate", isPlate(box));
    }
  }
}
