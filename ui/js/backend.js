// The Rust side: Tauri commands in the desktop app, HTTP on the development server.

const tauri = window.__TAURI__;

export async function call(cmd, args = {}) {
  const request = { cmd, ...args };
  if (tauri) return tauri.core.invoke("call", { request });
  const response = await fetch("/api", { method: "POST", body: JSON.stringify(request) });
  if (!response.ok) throw new Error(await response.text());
  return response.json();
}

export function openLink(url) {
  if (tauri) return tauri.core.invoke("open_link", { url });
  window.open(url, "_blank", "noopener");
}

/** Where the notes come from. Only the desktop app can change it. */
export const vault = tauri && {
  /** Folder in use, or null for the book inside the program. */
  current: () => tauri.core.invoke("vault"),
  /** Asks for a folder. Resolves to false if the reader changes their mind. */
  choose: () => tauri.core.invoke("choose_vault"),
  useBuiltIn: () => tauri.core.invoke("use_built_in"),
};
