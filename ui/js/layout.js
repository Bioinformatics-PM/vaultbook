// Geometry of the page, and the settings that decide where pages break.
// Pages always have the same size, whatever the window: the book is scaled as a whole. A page
// number therefore stays true when the window changes. Sizes match css/page.css.

import { language } from "./i18n.js";

export const PAGE = 600;
export const COLUMN = 492;

/** Page heights: a short page keeps the text readable in a low window. */
const HEIGHTS = { tall: 820, short: 640 };

export const SIZES = [
  { label: "S", px: 15 },
  { label: "M", px: 16.5 },
  { label: "L", px: 18.5 },
  { label: "XL", px: 21 },
];

export const DEPTHS = ["Essentials", "Full", "Deep"];

export const layout = { format: "tall", size: 1, depth: 2, maths: "rusty" };

export const pageHeight = () => HEIGHTS[layout.format];

/** Page counts are kept under this name. Bump the version when css/page.css moves a line. */
export const layoutKey = () => `v3|${layout.format}|${SIZES[layout.size].px}|${layout.depth}|${layout.maths}|${language}`;

/** Best page format, scale and number of pages side by side for a window. */
export function fit(width, height) {
  const scaleOf = (format, pages) => Math.min((height - 28) / HEIGHTS[format], (width - 40) / (PAGE * pages + 34));
  const format = scaleOf("tall", 2) < 0.8 && (height - 28) / HEIGHTS.tall < 0.8 ? "short" : "tall";
  const pages = scaleOf(format, 2) < 0.62 ? 1 : 2;
  return { format, pages, scale: Math.min(scaleOf(format, pages), 1.6) };
}

export function applyLayout(flow) {
  flow.dataset.show = layout.depth;
  flow.dataset.maths = layout.maths;
  flow.style.setProperty("--size", `${SIZES[layout.size].px}px`);
}
