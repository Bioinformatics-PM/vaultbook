# Vaultbook

Reads an Obsidian vault as one real book: pages that turn, a table of contents, page numbers, and a path that says what to learn next.

![The open book, with the path on the right](docs/book.png)

The program contains [bioinformatics-knowledge](https://github.com/Bioinformatics-PM/bioinformatics-knowledge), a course in biology, chemistry, physics, mathematics, statistics, computer science and bioinformatics. It works offline and also opens any other vault.

## What it does

- **Path.** Pick a goal ("Judge a p-value") and the book lists the chapters to read, in order, from their prerequisites. Tick what you already know: what it relied on leaves the path too. Or read from front to back.
- **Reading depth.** Essentials, Full or Deep: the same chapter with fewer or more sections.
- **Search.** Chapters, sections, formulas, code, exercises and warnings, as you type. A number opens that page.
- **Exercises.** The solution stays closed until you ask. Say how it went, and the exercise comes back in 1 day to 6 months.
- **Maths, gently.** Click a formula to get its symbols one by one, each with the chapter that explains it. The "Aa" menu says whether you are rusty or fluent.
- **Paper.** White, sepia or night, four text sizes.

![Parts and goals](docs/plan.png)

## Install

Download the file for your system from the [releases](https://github.com/Bioinformatics-PM/vaultbook/releases). On Windows, `Vaultbook_*-setup.exe` installs it and `vaultbook.exe` runs on its own. The program is not signed, so Windows SmartScreen asks for a confirmation the first time.

## Keyboard

| Key | Does |
| --- | --- |
| `→` `←`, `Page Down` `Page Up`, `Space` | turn the page |
| `Home` `End` | first and last page of the chapter |
| `/`, `Ctrl+K`, `Ctrl+F` | search, or go to a page number |
| `Esc` | close what is open over the book |

## Read your own vault

"Aa", then "Open a folder". Every top-level folder is a part of the book, every subfolder a section, every note a chapter. Nothing in the vault is changed, and progress is kept outside it.

Vaultbook understands wikilinks, callouts, footnotes, LaTeX, Mermaid, tables and images, and gives a meaning to:

| In the vault | In the book |
| --- | --- |
| `prerequisites:` in the properties, a list of links | the order of the path |
| a note tagged `type/moc`, with a "Learning path" list | the introduction of a part or section, and the order of its chapters |
| `> [!abstract]` | the summary at the top of a chapter |
| `> [!question] Exercise 1 (L2)`, then `> [!success]- Solution` | an exercise and its solution |
| `> [!tip] In plain words` | an explanation shown to those who are rusty in maths |

A `vaultbook.toml` at the root of the vault sets the rest: title, colors, folders to leave out, sections shown at each depth, goals. Every key is optional. [`books/bioinformatics.toml`](books/bioinformatics.toml) is a complete example.

## Develop

| Folder | Content |
| --- | --- |
| `crates/core` | everything about the book: notes, order, paths, HTML, search, progress |
| `ui` | the interface: plain HTML, CSS and JavaScript, no build step |
| `src-tauri` | the desktop app, a window over the two above |
| `crates/devserver` | the same interface in a browser |
| `tests` | drives the interface over a small sample vault |

```sh
git clone https://github.com/Bioinformatics-PM/bioinformatics-knowledge
git clone https://github.com/Bioinformatics-PM/vaultbook
cd vaultbook

cargo run -- ../bioinformatics-knowledge      # in a browser, http://127.0.0.1:4180
cargo run -p vaultbook                        # the app
cargo test && npm ci --prefix tests && npm test --prefix tests
npx @tauri-apps/cli@2 build                   # the installers, in target/release/bundle
```

The app needs the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) of your system. `VAULTBOOK_VAULT` names the folder of the built-in book if it is not next to this repository.

**How pages are numbered.** Only the web view knows where a page breaks. So a page always has the same size, and the whole book is scaled to the window. Each chapter is laid out once in a hidden copy while the reader is idle, and its number of pages is kept. Until all are counted, estimated numbers are marked with `~`.

## License

The program: [MIT](LICENSE). Its built-in book: [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), code snippets MIT, by [bioinformatics-knowledge](https://github.com/Bioinformatics-PM/bioinformatics-knowledge).

Included with their licenses next to them: [Source Serif, Source Sans and Source Code](https://github.com/adobe-fonts), [STIX Two Math](https://github.com/stipub/stixfonts) (SIL Open Font License) and [Mermaid](https://github.com/mermaid-js/mermaid) (MIT).
