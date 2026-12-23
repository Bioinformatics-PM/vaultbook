// The language of the interface. The English sentence is the key, so the code reads well and a
// missing translation shows in English. The text of the books is never translated.

import { FRENCH, NOUNS } from "./french.js";

export const LANGUAGES = [
  ["en", "English"],
  ["fr", "Français"],
];

export let language = "en";

export function setLanguage(name) {
  language = name;
  document.documentElement.lang = name;
}

/** A sentence in the language of the reader: `t("Stage {n}", { n: 3 })`. */
export function t(text, values = {}) {
  const sentence = (language === "fr" && FRENCH[text]) || text;
  return sentence.replace(/\{(\w+)\}/g, (_, name) => values[name]);
}

export const number = (n) => n.toLocaleString(language);

export const percent = (ratio) => ratio.toLocaleString(language, { style: "percent" });

/** `count(2, "chapter")` gives "2 chapters". */
export function count(n, noun) {
  const [one, many] = language === "fr" ? NOUNS[noun] : [noun, `${noun}s`];
  // French says "0 chapitre", English "0 chapters".
  const single = language === "fr" ? n < 2 : n === 1;
  return `${number(n)} ${single ? one : many}`;
}

export function duration(minutes) {
  return minutes < 60 ? `${minutes} min` : `${number(Math.round(minutes / 60))} h`;
}

export function inDays(days) {
  if (days <= 0) return t("today");
  return days === 1 ? t("tomorrow") : t("in {days} days", { days: number(days) });
}
