//! What the interface can ask. The desktop app and the development server both go through [`Api::call`].

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Mutex, OnceLock, PoisonError},
    thread,
};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    book::{Book, ChapterId},
    math, path,
    render::{self, Kind, Piece, Stats},
    search::Search,
    source::Files,
    store::{Day, Grade, Store},
};

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    /// The whole table of contents, the settings and the progress.
    Library,
    /// One chapter, ready to be laid out.
    Chapter {
        id: ChapterId,
    },
    /// What is left to read before a chapter, or in the whole book.
    Path {
        goal: Option<ChapterId>,
    },
    Search {
        query: String,
        kind: Option<Kind>,
    },
    /// A formula and the meaning of its symbols.
    Explain {
        tex: String,
    },
    SetLearned {
        id: ChapterId,
        learned: bool,
    },
    Grade {
        id: ChapterId,
        exercise: u32,
        grade: Grade,
        today: Day,
    },
    Reviews,
    Set {
        key: String,
        value: Value,
    },
    /// Page counts already measured under a layout.
    Pages {
        layout: String,
    },
    SavePages {
        layout: String,
        counts: Vec<(ChapterId, u32)>,
    },
}

pub struct Api {
    book: Book,
    stats: Vec<Stats>,
    /// Fingerprint of each chapter: a page count holds as long as it does not change.
    hashes: Vec<String>,
    store: Mutex<Store>,
    /// Pieces wait here until the first search builds the index.
    pieces: Mutex<Vec<Vec<Piece>>>,
    search: OnceLock<Mutex<Search>>,
}

#[derive(Serialize)]
struct ChapterInfo<'a> {
    title: &'a str,
    part: usize,
    section: usize,
    number: usize,
    stage: u8,
    objective: Option<String>,
    /// Reading time at each depth.
    minutes: [usize; 3],
    exercises: usize,
    needs: &'a [ChapterId],
}

impl Api {
    /// Loads a book. Progress is kept in `store`, or forgotten at the end without one.
    pub fn open(files: Files, store: Option<&Path>) -> Result<Self> {
        let book = Book::new(files)?;
        let store = Store::open(store).context("cannot open the progress file")?;
        let pages = in_parallel(&book, |id| render::render(&book, &book.chapters[id].note.body, false));
        let hashes = book.chapters.iter().map(|c| fingerprint(&c.note.body)).collect();
        let (pieces, stats) = pages.into_iter().map(|p| (p.pieces, p.stats)).unzip();
        Ok(Self { book, stats, hashes, store: Mutex::new(store), pieces: Mutex::new(pieces), search: OnceLock::new() })
    }

    pub fn title(&self) -> &str {
        &self.book.config.title
    }

    pub fn call(&self, request: Request) -> Result<Value> {
        match request {
            Request::Library => self.library(),
            Request::Chapter { id } => self.chapter(id),
            Request::Path { goal } => self.path(goal),
            Request::Search { query, kind } => {
                let hits = lock(self.search()?).find(&query, kind)?;
                Ok(serde_json::to_value(hits)?)
            }
            Request::Explain { tex } => Ok(self.explain(&tex)),
            Request::SetLearned { id, learned } => {
                lock(&self.store).set_learned(self.known(id)?, learned)?;
                Ok(Value::Null)
            }
            Request::Grade { id, exercise, grade, today } => {
                Ok(json!(lock(&self.store).grade(self.known(id)?, exercise, grade, today)?))
            }
            Request::Reviews => {
                let reviews = lock(&self.store).reviews()?;
                // An exercise whose chapter is gone from the vault is kept, but not shown.
                let shown = reviews.iter().filter_map(|r| {
                    let id = self.book.chapter(&r.chapter)?;
                    (r.exercise as usize <= self.stats[id].exercises)
                        .then(|| json!({ "id": id, "exercise": r.exercise, "due": r.due }))
                });
                Ok(shown.collect())
            }
            Request::Set { key, value } => {
                lock(&self.store).set(&key, &value)?;
                Ok(Value::Null)
            }
            Request::Pages { layout } => {
                let pages = lock(&self.store).pages(&layout)?;
                let valid = self.book.chapters.iter().zip(&self.hashes).map(|(chapter, hash)| {
                    pages.get(&chapter.note.title).filter(|(h, _)| h == hash).map(|(_, count)| *count)
                });
                Ok(json!(valid.collect::<Vec<_>>()))
            }
            Request::SavePages { layout, counts } => {
                let rows = counts.iter().filter_map(|&(id, count)| {
                    Some((self.book.chapters.get(id)?.note.title.as_str(), self.hashes[id].as_str(), count))
                });
                lock(&self.store).save_pages(&layout, rows)?;
                Ok(Value::Null)
            }
        }
    }

    /// Builds the search index. The first search does it anyway: calling this early hides the wait.
    pub fn warm_up(&self) -> Result<()> {
        self.search().map(|_| ())
    }

    fn search(&self) -> Result<&Mutex<Search>> {
        if let Some(search) = self.search.get() {
            return Ok(search);
        }
        // Holding the pieces makes a second caller wait instead of building the index twice.
        let mut pieces = lock(&self.pieces);
        if self.search.get().is_none() {
            let index = Search::build(&self.book, &pieces)?;
            pieces.clear();
            let _ = self.search.set(Mutex::new(index));
        }
        self.search.get().ok_or_else(|| anyhow!("the search index is not available"))
    }

    fn library(&self) -> Result<Value> {
        let book = &self.book;
        let (learned, settings) = {
            let store = lock(&self.store);
            (store.learned()?, store.settings()?)
        };
        let html = |text: &Option<String>| text.as_ref().map(|t| render::inline(book, t));
        let parts: Vec<_> = book
            .parts
            .iter()
            .map(|part| {
                let sections: Vec<_> = part
                    .sections
                    .iter()
                    .map(|s| json!({ "title": s.title, "intro": html(&s.intro), "first": s.chapters.start, "count": s.chapters.len() }))
                    .collect();
                json!({ "title": part.title, "tab": part.tab, "color": part.color, "intro": html(&part.intro), "sections": sections })
            })
            .collect();
        let speed = book.config.words_per_minute as usize;
        let chapters: Vec<_> = book
            .chapters
            .iter()
            .zip(&self.stats)
            .map(|(chapter, stats)| ChapterInfo {
                title: &chapter.note.title,
                part: chapter.part,
                section: chapter.section,
                number: chapter.number,
                stage: chapter.stage,
                objective: html(&chapter.objective),
                minutes: stats.words.map(|w| w.div_ceil(speed).max(1)),
                exercises: stats.exercises,
                needs: &chapter.prerequisites,
            })
            .collect();
        let goals: Vec<_> = book
            .config
            .goals
            .iter()
            .filter_map(|goal| Some(json!({ "label": goal.label, "id": book.chapter(&goal.chapter)? })))
            .collect();
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "title": book.config.title,
            "parts": parts,
            "chapters": chapters,
            "goals": goals,
            "learned": self.ids(&learned),
            "settings": settings,
        }))
    }

    fn chapter(&self, id: ChapterId) -> Result<Value> {
        self.known(id)?;
        let chapter = &self.book.chapters[id];
        let leads_to: Vec<_> = (0..self.book.chapters.len())
            .filter(|&other| self.book.chapters[other].prerequisites.contains(&id))
            .collect();
        Ok(json!({
            "html": render::render(&self.book, &chapter.note.body, true).html,
            "leads_to": leads_to,
            "related": self.ids(&chapter.note.related),
        }))
    }

    fn path(&self, goal: Option<ChapterId>) -> Result<Value> {
        let learned = lock(&self.store).learned()?;
        let known: HashSet<_> = self.ids(&learned).into_iter().collect();
        let order = |known: &HashSet<ChapterId>| -> Result<Vec<ChapterId>> {
            Ok(match goal {
                Some(id) => {
                    self.known(id)?;
                    path::to_goal(&self.book, id, known)
                }
                None => path::whole_book(&self.book, known),
            })
        };
        let done: Vec<_> = order(&HashSet::new())?.into_iter().filter(|id| known.contains(id)).collect();
        Ok(json!({ "done": done, "todo": order(&known)? }))
    }

    fn explain(&self, tex: &str) -> Value {
        let symbols: Vec<_> = math::symbols(tex)
            .into_iter()
            .map(
                |s| json!({ "sign": s.sign, "name": s.name, "meaning": s.meaning, "id": self.book.chapter(s.chapter) }),
            )
            .collect();
        json!({ "html": math::render(tex, true), "symbols": symbols })
    }

    /// Title of a chapter, or an error if there is no such chapter.
    fn known(&self, id: ChapterId) -> Result<&str> {
        self.book.chapters.get(id).map(|c| c.note.title.as_str()).ok_or_else(|| anyhow!("there is no chapter {id}"))
    }

    fn ids(&self, titles: &[String]) -> Vec<ChapterId> {
        titles.iter().filter_map(|t| self.book.chapter(t)).collect()
    }
}

/// Runs `f` on every chapter, on all cores, and returns the results in book order.
fn in_parallel<T: Send>(book: &Book, f: impl Fn(ChapterId) -> T + Sync) -> Vec<T> {
    let count = book.chapters.len();
    let threads = thread::available_parallelism().map_or(1, usize::from).min(count.max(1));
    let mut results: HashMap<ChapterId, T> = thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|worker| {
                let f = &f;
                scope.spawn(move || (worker..count).step_by(threads).map(|id| (id, f(id))).collect::<Vec<_>>())
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    });
    (0..count).filter_map(|id| results.remove(&id)).collect()
}

/// A failed call must not lock the reader out of the following ones.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// FNV-1a. Unlike the hasher of the standard library, it gives the same value in every version.
fn fingerprint(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api() -> Api {
        let note = |needs: &str, body: &str| format!("---\nprerequisites: [{needs}]\n---\n{body}");
        let files = Files {
            config: Some("title = \"Test\"\n[[goals]]\nlabel = \"Reach C\"\nchapter = \"C\"\n[[goals]]\nlabel = \"Gone\"\nchapter = \"Z\"\n".into()),
            notes: vec![
                ("p/A.md".into(), note("", "Alpha.\n\n> [!question] Exercise 1 (L1)\n> Why?\n")),
                ("p/B.md".into(), note("\"[[A]]\"", "Beta.")),
                ("p/C.md".into(), note("\"[[B]]\"", "Gamma $\\sum x$.")),
            ],
            assets: HashMap::new(),
        };
        Api::open(files, None).unwrap()
    }

    fn call(api: &Api, request: Value) -> Value {
        api.call(serde_json::from_value(request).unwrap()).unwrap()
    }

    #[test]
    fn the_library_describes_the_book() {
        let library = call(&api(), json!({ "cmd": "library" }));
        assert_eq!(library["title"], "Test");
        assert_eq!(library["chapters"][2]["needs"], json!([1]));
        assert_eq!(library["chapters"][0]["exercises"], 1);
        assert_eq!(library["goals"], json!([{ "label": "Reach C", "id": 2 }]), "a goal without a chapter is left out");
    }

    #[test]
    fn learning_a_chapter_shortens_the_path() {
        let api = api();
        assert_eq!(call(&api, json!({ "cmd": "path", "goal": 2 })), json!({ "done": [], "todo": [0, 1, 2] }));
        call(&api, json!({ "cmd": "set_learned", "id": 1, "learned": true }));
        assert_eq!(call(&api, json!({ "cmd": "path", "goal": 2 })), json!({ "done": [1], "todo": [2] }));
        assert_eq!(call(&api, json!({ "cmd": "path", "goal": null })), json!({ "done": [1], "todo": [0, 2] }));
    }

    #[test]
    fn grades_pages_and_search_round_trip() {
        let api = api();
        assert_eq!(call(&api, json!({ "cmd": "grade", "id": 0, "exercise": 1, "grade": "good", "today": 10 })), 13);
        call(&api, json!({ "cmd": "grade", "id": 0, "exercise": 9, "grade": "good", "today": 10 }));
        assert_eq!(call(&api, json!({ "cmd": "reviews" })), json!([{ "id": 0, "exercise": 1, "due": 13 }]));
        call(&api, json!({ "cmd": "save_pages", "layout": "x", "counts": [[1, 4], [99, 1]] }));
        assert_eq!(call(&api, json!({ "cmd": "pages", "layout": "x" })), json!([null, 4, null]));
        assert_eq!(call(&api, json!({ "cmd": "search", "query": "gam", "kind": null }))[0]["chapter"], 2);
        assert_eq!(call(&api, json!({ "cmd": "explain", "tex": "\\sum x" }))["symbols"][0]["name"], "sum");
    }

    #[test]
    fn an_unknown_chapter_is_an_error() {
        assert!(api().call(Request::Chapter { id: 99 }).is_err());
        assert!(api().call(Request::SetLearned { id: 99, learned: true }).is_err());
    }
}
