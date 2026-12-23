// Small helpers around the DOM.

/** Creates an element: `h("button", { class: "action", onclick: f }, "Text")`. */
export function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key.startsWith("on")) el.addEventListener(key.slice(2), value);
    else if (key === "html") el.innerHTML = value;
    else el.setAttribute(key, value === true ? "" : value);
  }
  el.append(...children.flat().filter((c) => c !== undefined && c !== null && c !== false));
  return el;
}

export const $ = (id) => document.getElementById(id);

/** Buttons of which one is on: `options` are `[value, content, title]`. */
export function choice(label, options, current, onpick) {
  return h(
    "div",
    { class: "choice", role: "group", "aria-label": label },
    options.map(([value, content, title]) =>
      h("button", { type: "button", title, "aria-pressed": String(value === current), onclick: () => onpick(value) }, content),
    ),
  );
}

/** How much of something is done. The number is always written next to it. */
export function meter(done, total) {
  return h("div", { class: "meter", "aria-hidden": "true" }, h("i", { style: `width:${total > 0 ? (100 * done) / total : 0}%` }));
}

/** Days since 1970-01-01 where the reader is. */
export function today() {
  const now = new Date();
  return Math.floor((now.getTime() - now.getTimezoneOffset() * 60000) / 86400000);
}

let hiding;
export function toast(text) {
  const el = $("toast");
  el.textContent = text;
  el.classList.add("on");
  clearTimeout(hiding);
  hiding = setTimeout(() => el.classList.remove("on"), 2600);
}
