//! The book: parts, sections and chapters, in reading order, and what each link points to.

use std::collections::HashMap;

use crate::{
    config::{Config, PartStyle},
    note::{self, Note, PathItem},
    source::Files,
};

const PALETTE: [&str; 8] = ["#1b6b45", "#96480f", "#8c2f6b", "#2450a8", "#6b3aa8", "#0d6470", "#a3283f", "#555f1b"];

/// Position of a chapter in [`Book::chapters`], which is also its place in the book.
pub type ChapterId = usize;

#[derive(Debug)]
pub struct Book {
    pub title: String,
    pub config: Config,
    pub parts: Vec<Part>,
    pub chapters: Vec<Chapter>,
    pub assets: HashMap<String, Vec<u8>>,
    names: HashMap<String, Target>,
}

#[derive(Debug)]
pub struct Part {
    pub title: String,
    pub tab: String,
    pub color: String,
    pub icon: Option<String>,
    /// Markdown.
    pub intro: Option<String>,
    pub sections: Vec<Section>,
}

#[derive(Debug)]
pub struct Section {
    pub title: String,
    /// Markdown.
    pub intro: Option<String>,
    pub chapters: std::ops::Range<ChapterId>,
}

#[derive(Debug)]
pub struct Chapter {
    pub note: Note,
    pub part: usize,
    pub section: usize,
    /// Number inside its section, from 1.
    pub number: usize,
    pub stage: u8,
    pub objective: Option<String>,
    pub prerequisites: Vec<ChapterId>,
}

/// What a `[[link]]` leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Chapter(ChapterId),
    Section(usize, usize),
    Part(usize),
    /// A note outside the book, such as a bibliography entry, with its web address if it has one.
    Reference(Option<String>),
}

/// Notes of one folder, with its map of content set apart.
#[derive(Default)]
struct Folder {
    map: Option<Note>,
    notes: Vec<Note>,
}

impl Book {
    pub fn new(files: Files) -> anyhow::Result<Self> {
        let config = files.config.as_deref().map(Config::parse).transpose()?.unwrap_or_default();
        let mut references = vec![];
        // part folder -> section folder -> notes. `files.notes` is sorted, so folders come in order.
        let mut tree: Vec<(String, Vec<(String, Folder)>)> = vec![];
        for (path, text) in &files.notes {
            let note = Note::parse(path, text);
            let folders: Vec<_> = path.split('/').collect();
            if config.exclude.iter().any(|e| e == folders[0]) {
                references.push(note);
                continue;
            }
            let part = if folders.len() > 1 { folders[0] } else { "" };
            let section = if folders.len() > 2 { folders[1] } else { "" };
            let sections = entry(&mut tree, part);
            let folder = entry(sections, section);
            let folder_title = pretty(if section.is_empty() { part } else { section });
            if note.has_tag("type/moc") || note.title == folder_title {
                folder.map.get_or_insert(note);
            } else {
                folder.notes.push(note);
            }
        }

        let title = config.title.clone().or(Some(files.name).filter(|n| !n.is_empty()));
        let mut book = Self {
            title: title.unwrap_or_else(|| "Vaultbook".to_owned()),
            config,
            parts: vec![],
            chapters: vec![],
            assets: files.assets,
            names: HashMap::new(),
        };
        for (name, sections) in tree {
            book.add_part(&name, sections);
        }
        book.index_names(references);
        book.link_prerequisites();
        Ok(book)
    }

    fn add_part(&mut self, folder: &str, folders: Vec<(String, Folder)>) {
        let part = self.parts.len();
        let first = self.chapters.len();
        let (mut map, mut sections) = (None, vec![]);
        for (name, mut content) in folders {
            // The map of the part itself sits next to the section folders.
            let section_map = if name.is_empty() {
                map = content.map.take();
                None
            } else {
                content.map.take()
            };
            let start = self.chapters.len();
            let order = section_map.as_ref().map(|m| note::learning_path(&m.body)).unwrap_or_default();
            for (number, (note, item)) in in_order(content.notes, &order).into_iter().enumerate() {
                self.chapters.push(Chapter {
                    note,
                    part,
                    section: sections.len(),
                    number: number + 1,
                    stage: item.and_then(|i| i.stage).unwrap_or(1),
                    objective: item.and_then(|i| i.objective.clone()),
                    prerequisites: vec![],
                });
            }
            if self.chapters.len() > start {
                sections.push(Section {
                    title: match &section_map {
                        Some(map) => map.title.clone(),
                        None if name.is_empty() => String::new(),
                        None => pretty(&name),
                    },
                    intro: section_map.and_then(|m| m.abstract_text()),
                    chapters: start..self.chapters.len(),
                });
            }
        }
        if self.chapters.len() == first {
            return;
        }
        let title = map.as_ref().map_or_else(|| pretty(folder), |m| m.title.clone());
        let title = if title.is_empty() { self.title.clone() } else { title };
        let style = self.config.parts.iter().find(|p| p.folder == folder);
        let or_default = |f: fn(&PartStyle) -> Option<&String>, default: &str| {
            style.and_then(f).map_or_else(|| default.to_owned(), Clone::clone)
        };
        self.parts.push(Part {
            tab: or_default(|s| s.tab.as_ref(), &title),
            color: or_default(|s| s.color.as_ref(), PALETTE[part % PALETTE.len()]),
            icon: style.and_then(|s| s.icon.clone()),
            intro: map.and_then(|m| m.abstract_text()),
            title,
            sections,
        });
    }

    fn index_names(&mut self, references: Vec<Note>) {
        let mut names = HashMap::new();
        for (p, part) in self.parts.iter().enumerate() {
            for (s, section) in part.sections.iter().enumerate() {
                names.entry(section.title.to_lowercase()).or_insert(Target::Section(p, s));
            }
            names.insert(part.title.to_lowercase(), Target::Part(p));
        }
        for note in references {
            names.entry(note.title.to_lowercase()).or_insert(Target::Reference(note.url));
        }
        for (id, chapter) in self.chapters.iter().enumerate() {
            names.insert(chapter.note.title.to_lowercase(), Target::Chapter(id));
        }
        // An alias never hides a real title.
        for (id, chapter) in self.chapters.iter().enumerate() {
            for alias in &chapter.note.aliases {
                names.entry(alias.to_lowercase()).or_insert(Target::Chapter(id));
            }
        }
        self.names = names;
    }

    fn link_prerequisites(&mut self) {
        for id in 0..self.chapters.len() {
            let mut found: Vec<_> = self.chapters[id]
                .note
                .prerequisites
                .iter()
                .filter_map(|t| self.chapter(t))
                .filter(|&p| p != id)
                .collect();
            let mut seen = std::collections::HashSet::new();
            found.retain(|p| seen.insert(*p));
            self.chapters[id].prerequisites = found;
        }
    }

    pub fn target(&self, title: &str) -> Option<&Target> {
        self.names.get(&title.to_lowercase())
    }

    pub fn chapter(&self, title: &str) -> Option<ChapterId> {
        match self.target(title)? {
            Target::Chapter(id) => Some(*id),
            _ => None,
        }
    }

    pub fn title(&self, id: ChapterId) -> &str {
        &self.chapters[id].note.title
    }
}

/// Sorts notes by their place in the learning path; the ones it does not mention come last, by title.
fn in_order(notes: Vec<Note>, path: &[PathItem]) -> Vec<(Note, Option<&PathItem>)> {
    let place: HashMap<_, _> = path.iter().enumerate().rev().map(|(i, item)| (item.title.as_str(), i)).collect();
    let mut placed: Vec<_> = notes.into_iter().map(|n| (place.get(n.title.as_str()).copied(), n)).collect();
    placed.sort_by(|(a, x), (b, y)| (a.unwrap_or(usize::MAX), &x.title).cmp(&(b.unwrap_or(usize::MAX), &y.title)));
    placed.into_iter().map(|(i, note)| (note, i.map(|i| &path[i]))).collect()
}

/// Value of `key` in an ordered list, added if it is missing.
fn entry<'a, T: Default>(list: &'a mut Vec<(String, T)>, key: &str) -> &'a mut T {
    let at = list.iter().position(|(k, _)| k == key).unwrap_or_else(|| {
        list.push((key.to_owned(), T::default()));
        list.len() - 1
    });
    &mut list[at].1
}

/// `05-Probability-and-Statistics` gives `Probability and Statistics`.
fn pretty(folder: &str) -> String {
    let name = folder.trim_start_matches(|c: char| c.is_ascii_digit());
    let name = if name.len() < folder.len() { name.trim_start_matches(['-', '_', ' ', '.']) } else { folder };
    if name.contains(' ') { name.to_owned() } else { name.replace(['-', '_'], " ") }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A small book: `(path, body)` for each note, and its settings.
    pub(crate) fn book(notes: &[(&str, &str)], config: &str) -> Book {
        let mut notes: Vec<_> = notes.iter().map(|(p, b)| ((*p).to_owned(), (*b).to_owned())).collect();
        notes.sort();
        Book::new(Files { config: Some(config.to_owned()), notes, ..Files::default() }).unwrap()
    }

    #[test]
    fn follows_the_learning_path_then_the_alphabet() {
        let b = book(
            &[
                ("01-Life/Life.md", "---\ntags: [type/moc]\n---\n> [!abstract]\n> All of life."),
                ("01-Life/02-Cells/Cells.md", "## Learning path\n### Stage 2\n1. [[Zygote]]: grow.\n2. [[Later]]\n"),
                ("01-Life/02-Cells/Atom.md", ""),
                ("01-Life/02-Cells/Zygote.md", ""),
                ("02-Empty/Empty.md", "---\ntags: [type/moc]\n---\n"),
                ("90-Sources/Book.md", "---\nurl: \"https://example.org\"\n---\n"),
            ],
            "exclude = [\"90-Sources\"]",
        );
        let titles: Vec<_> = b.chapters.iter().map(|c| (c.note.title.as_str(), c.number, c.stage)).collect();
        assert_eq!(titles, [("Zygote", 1, 2), ("Atom", 2, 1)]);
        assert_eq!(b.chapters[0].objective.as_deref(), Some("grow."));
        assert_eq!(b.parts.len(), 1, "a part without chapters is left out");
        assert_eq!((b.parts[0].title.as_str(), b.parts[0].intro.as_deref()), ("Life", Some("All of life.")));
        assert_eq!(b.target("cells"), Some(&Target::Section(0, 0)));
        assert_eq!(b.target("Book"), Some(&Target::Reference(Some("https://example.org".into()))));
        assert_eq!(b.target("Later"), None);
    }

    #[test]
    fn a_flat_vault_is_one_part() {
        let b = book(
            &[("b.md", ""), ("a.md", "---\nprerequisites: [\"[[B]]\", \"[[a]]\", \"[[b]]\"]\n---\n")],
            "title = \"Mine\"",
        );
        assert_eq!((b.parts.len(), b.parts[0].title.as_str(), b.parts[0].sections.len()), (1, "Mine", 1));
        assert_eq!(b.chapters[0].prerequisites, [1], "no duplicate, no self reference");
    }

    #[test]
    fn folder_names_become_titles() {
        assert_eq!(pretty("05-Probability-and-Statistics"), "Probability and Statistics");
        assert_eq!(pretty("My notes - 2026"), "My notes - 2026");
        assert_eq!(pretty("2026"), "");
    }
}
