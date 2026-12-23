// The Rust side: Tauri commands in the desktop app, HTTP on the development server.

const tauri = window.__TAURI__;
const invoke = tauri?.core.invoke;

/** Asks the library, or one of its books when `args` has a `book`. */
export async function call(cmd, args = {}) {
  const request = { cmd, ...args };
  if (tauri) return invoke("call", { request });
  const response = await fetch("/api", { method: "POST", body: JSON.stringify(request) });
  if (!response.ok) throw new Error(await response.text());
  return response.json();
}

export function openLink(url) {
  if (tauri) return invoke("open_link", { url });
  window.open(url, "_blank", "noopener");
}

/** Asks for a folder of notes. Null if the reader changes their mind. */
export async function chooseFolder() {
  return tauri ? invoke("choose_folder") : prompt("Folder of notes, on the server");
}

export const pdf = {
  /** Asks where to save. False if the reader changes their mind. */
  choose: async (name) => (tauri ? invoke("choose_pdf", { name }) : true),
  /**
   * Prints the page. Gives the file, or null if the print window of the system took over.
   * `volume` ends the name of the file when there are several.
   */
  save: async (volume) => (tauri ? invoke("save_pdf", { volume }) : ((await window.print()) ?? null)),
  /** Opens the file, or its folder. */
  open: (folder) => invoke("open_pdf", { folder }),
};
