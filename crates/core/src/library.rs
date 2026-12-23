//! The reader's books: the one that comes with the program, and folders of notes.
//! The desktop app and the development server both go through [`Library::call`].

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    api::Api,
    config::Config,
    source::Files,
    store::{Day, Store, Summary},
};

/// The list of books and the preferences, next to the progress files.
const SHELF_FILE: &str = "library.json";
/// Until 0.1.1 this file held the path of the only folder that could be open.
const OLD_CHOICE: &str = "vault.txt";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Reads the book that comes with the program.
type BuiltIn = Box<dyn Fn() -> Result<Files> + Send + Sync>;

pub struct Library {
    data: PathBuf,
    built_in: BuiltIn,
    shelf: Mutex<Shelf>,
    /// Books already loaded, by id.
    open: Mutex<HashMap<String, Arc<Api>>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Shelf {
    /// Version of the program that wrote the file: a new one may bring a new built-in book.
    version: String,
    books: Vec<Entry>,
    /// Settings shared by all the books: language, paper, last book read.
    preferences: BTreeMap<String, Value>,
}

/// A book as the shelf shows it, without loading it.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    id: String,
    /// None for the book that comes with the program.
    folder: Option<PathBuf>,
    /// Name of its progress file.
    progress: String,
    title: String,
    chapters: usize,
    /// Color of each part.
    colors: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Request {
    /// Every book with the reader's progress, and the preferences.
    Shelf { today: Day },
    /// Adds a folder of notes and returns the id of the book.
    AddBook { folder: PathBuf },
    /// Takes a book off the shelf. Its notes and its progress stay on the disk.
    RemoveBook { id: String },
    /// Keeps a setting shared by all the books.
    Prefer { key: String, value: Value },
}

impl Library {
    /// Opens the library kept in `data`. The first time, it holds the built-in book.
    pub fn open(data: PathBuf, built_in: impl Fn() -> Result<Files> + Send + Sync + 'static) -> Result<Self> {
        fs::create_dir_all(&data).with_context(|| format!("cannot write in {}", data.display()))?;
        let shelf = match fs::read_to_string(data.join(SHELF_FILE)) {
            // A damaged list must not lock the reader out: progress is kept elsewhere.
            Ok(text) => serde_json::from_str(&text).inspect_err(|e| eprintln!("{SHELF_FILE}: {e}")).unwrap_or_default(),
            Err(_) => Shelf::default(),
        };
        let library =
            Self { data, built_in: Box::new(built_in), shelf: Mutex::new(shelf), open: Mutex::new(HashMap::new()) };
        library.update()?;
        Ok(library)
    }

    /// Answers the interface. A request with a `book` is about that book, the others about the library.
    pub fn call(&self, request: Value) -> Result<Value> {
        match request.get("book").and_then(Value::as_str) {
            Some(id) => self.book(id)?.call(serde_json::from_value(request)?),
            None => self.answer(serde_json::from_value(request)?),
        }
    }

    /// A book of the shelf, loaded if it is not yet.
    pub fn book(&self, id: &str) -> Result<Arc<Api>> {
        // Holding the lock while loading makes a second caller wait instead of loading the book twice.
        let mut open = lock(&self.open);
        if let Some(book) = open.get(id) {
            return Ok(book.clone());
        }
        let entry = lock(&self.shelf).books.iter().find(|b| b.id == id).cloned();
        let entry = entry.ok_or_else(|| anyhow!("there is no book {id}"))?;
        let files = self.files(entry.folder.as_deref())?;
        let book = self.load(files, &entry.progress)?;
        // The notes may have changed since the last time.
        self.edit(|shelf| {
            if let Some(entry) = shelf.books.iter_mut().find(|b| b.id == id) {
                entry.describe(&book);
            }
        })?;
        open.insert(entry.id, book.clone());
        Ok(book)
    }

    fn answer(&self, request: Request) -> Result<Value> {
        match request {
            Request::Shelf { today } => self.shelf(today),
            Request::AddBook { folder } => Ok(json!(self.add(Some(folder))?)),
            Request::RemoveBook { id } => {
                lock(&self.open).remove(&id);
                self.edit(|shelf| shelf.books.retain(|b| b.id != id || b.folder.is_none()))?;
                Ok(Value::Null)
            }
            Request::Prefer { key, value } => {
                self.edit(|shelf| shelf.preferences.insert(key, value))?;
                Ok(Value::Null)
            }
        }
    }

    fn shelf(&self, today: Day) -> Result<Value> {
        let shelf = lock(&self.shelf).clone();
        let books: Vec<_> = shelf
            .books
            .iter()
            .map(|book| {
                let file = self.progress_file(&book.progress);
                let summary =
                    if file.exists() { Store::open(Some(&file))?.summary(today)? } else { Summary::default() };
                Ok(json!({
                    "id": book.id,
                    "title": book.title,
                    "folder": book.folder,
                    "missing": book.folder.as_ref().is_some_and(|f| !f.is_dir()),
                    "chapters": book.chapters,
                    "colors": book.colors,
                    // A learned chapter may have left the notes since.
                    "learned": summary.learned.min(book.chapters),
                    "due": summary.due,
                    "place": summary.place,
                }))
            })
            .collect::<Result<_>>()?;
        Ok(json!({ "version": VERSION, "books": books, "preferences": shelf.preferences }))
    }

    /// Puts the built-in book on the shelf, as this version of the program has it.
    fn update(&self) -> Result<()> {
        let built_in = {
            let shelf = lock(&self.shelf);
            let id = shelf.books.iter().find(|b| b.folder.is_none()).map(|b| b.id.clone());
            if id.is_some() && shelf.version == VERSION {
                return Ok(());
            }
            id
        };
        let id = match built_in {
            Some(id) => self.book(&id).map(|_| id)?,
            None => self.add(None)?,
        };
        let old = self.data.join(OLD_CHOICE);
        if let Ok(folder) = fs::read_to_string(&old) {
            // The chosen folder may have moved: the reader can add it again.
            let last = self.add(Some(folder.into())).inspect_err(|e| eprintln!("{e:#}")).unwrap_or(id);
            self.edit(|shelf| shelf.preferences.insert("last".to_owned(), json!(last)))?;
            fs::remove_file(old)?;
        }
        self.edit(|shelf| VERSION.clone_into(&mut shelf.version))
    }

    /// Adds a folder, or the built-in book, and returns its id. Nothing changes if it cannot be read.
    fn add(&self, folder: Option<PathBuf>) -> Result<String> {
        let known = lock(&self.shelf).books.iter().find(|b| b.folder == folder).map(|b| b.id.clone());
        if let Some(id) = known {
            return Ok(id);
        }
        let files = self.files(folder.as_deref())?;
        let named = files.config.as_deref().map(Config::parse).transpose()?.and_then(|c| c.title);
        let slug = slug(named.as_deref().unwrap_or(&files.name));
        let id = {
            let shelf = lock(&self.shelf);
            let mut names = (1..).map(|n| if n == 1 { slug.clone() } else { format!("{slug}-{n}") });
            let free = |id: &String| shelf.books.iter().all(|b| b.id != *id && b.progress != *id);
            names.find(free).unwrap_or_default()
        };
        // Two copies of a book that names itself share their progress. Folders with the same name do not.
        let progress = if named.is_some() { slug } else { id.clone() };
        let book = self.load(files, &progress)?;
        let mut entry = Entry { id: id.clone(), folder, progress, title: String::new(), chapters: 0, colors: vec![] };
        entry.describe(&book);
        lock(&self.open).insert(id.clone(), book);
        self.edit(|shelf| shelf.books.push(entry))?;
        Ok(id)
    }

    fn files(&self, folder: Option<&Path>) -> Result<Files> {
        let Some(folder) = folder else { return (self.built_in)() };
        let mut files = Files::from_dir(folder)?;
        if files.config.is_none() {
            // A copy of the notes of the built-in book gets the settings of that book.
            files.config = (self.built_in)()?.config.filter(|text| describes(text, folder));
        }
        Ok(files)
    }

    fn load(&self, files: Files, progress: &str) -> Result<Arc<Api>> {
        let book = Arc::new(Api::open(files, Some(&self.progress_file(progress)))?);
        if book.book().chapters.is_empty() {
            bail!("no chapter found");
        }
        // The first search builds the index: do it before the reader asks.
        let ahead = book.clone();
        thread::spawn(move || ahead.warm_up());
        Ok(book)
    }

    fn progress_file(&self, name: &str) -> PathBuf {
        self.data.join(format!("{name}.db"))
    }

    /// Changes the shelf and writes it, through a second file so that a crash leaves a whole one.
    fn edit<T>(&self, change: impl FnOnce(&mut Shelf) -> T) -> Result<()> {
        let mut shelf = lock(&self.shelf);
        change(&mut shelf);
        let (file, draft) = (self.data.join(SHELF_FILE), self.data.join(format!("{SHELF_FILE}.new")));
        fs::write(&draft, serde_json::to_vec_pretty(&*shelf)?)?;
        fs::rename(draft, &file).with_context(|| format!("cannot write {}", file.display()))
    }
}

impl Entry {
    fn describe(&mut self, book: &Api) {
        let book = book.book();
        self.title.clone_from(&book.title);
        self.chapters = book.chapters.len();
        self.colors = book.parts.iter().map(|p| p.color.clone()).collect();
    }
}

/// Whether every part named in the settings is a folder of this vault.
fn describes(settings: &str, folder: &Path) -> bool {
    Config::parse(settings)
        .is_ok_and(|c| !c.parts.is_empty() && c.parts.iter().all(|p| folder.join(&p.folder).is_dir()))
}

fn slug(title: &str) -> String {
    let words: Vec<_> = title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { "book".to_owned() } else { words.join("-").to_lowercase() }
}

/// A failed call must not lock the reader out of the following ones.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for a test, with two small vaults that have the same name.
    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("vaultbook-library-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for vault in ["a/Notes", "b/Notes"] {
            fs::create_dir_all(root.join(vault).join("Part")).unwrap();
            fs::write(root.join(vault).join("Part/One.md"), "Text.").unwrap();
        }
        root
    }

    fn built_in() -> Result<Files> {
        let notes = vec![("p/A.md".to_owned(), "Alpha.".to_owned()), ("p/B.md".to_owned(), "Beta.".to_owned())];
        Ok(Files { config: Some("title = \"The Book\"".to_owned()), notes, ..Files::default() })
    }

    fn call(library: &Library, request: Value) -> Value {
        library.call(request).unwrap()
    }

    fn ids(library: &Library) -> Vec<String> {
        let shelf = call(library, json!({ "cmd": "shelf", "today": 0 }));
        shelf["books"].as_array().unwrap().iter().map(|b| b["id"].as_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn keeps_several_books_with_their_own_progress() {
        let root = folder("several");
        let data = root.join("data");
        let library = Library::open(data.clone(), built_in).unwrap();
        assert_eq!(ids(&library), ["the-book"]);
        assert_eq!(call(&library, json!({ "cmd": "add_book", "folder": root.join("a/Notes") })), "notes");
        assert_eq!(call(&library, json!({ "cmd": "add_book", "folder": root.join("b/Notes") })), "notes-2");
        assert_eq!(call(&library, json!({ "cmd": "add_book", "folder": root.join("a/Notes") })), "notes", "once only");
        assert!(library.call(json!({ "cmd": "add_book", "folder": data })).is_err(), "no notes in there");
        call(&library, json!({ "book": "notes", "cmd": "set_learned", "id": 0, "learned": true }));
        call(&library, json!({ "cmd": "prefer", "key": "language", "value": "fr" }));

        let library = Library::open(data, built_in).unwrap();
        let shelf = call(&library, json!({ "cmd": "shelf", "today": 0 }));
        assert_eq!(ids(&library), ["the-book", "notes", "notes-2"]);
        assert_eq!(shelf["preferences"]["language"], "fr");
        let facts = |i: usize| (shelf["books"][i]["title"].clone(), shelf["books"][i]["learned"].clone());
        assert_eq!(
            [facts(0), facts(1), facts(2)],
            [(json!("The Book"), json!(0)), (json!("Notes"), json!(1)), (json!("Notes"), json!(0))]
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_book_leaves_the_shelf_but_not_the_disk() {
        let root = folder("remove");
        let data = root.join("data");
        let library = Library::open(data.clone(), built_in).unwrap();
        call(&library, json!({ "cmd": "add_book", "folder": root.join("a/Notes") }));
        call(&library, json!({ "cmd": "remove_book", "id": "notes" }));
        call(&library, json!({ "cmd": "remove_book", "id": "the-book" }));
        assert_eq!(ids(&library), ["the-book"], "the built-in book stays");
        assert!(library.call(json!({ "book": "notes", "cmd": "library" })).is_err());
        assert!(data.join("notes.db").exists() && root.join("a/Notes/Part/One.md").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn takes_over_the_folder_and_the_progress_of_the_first_versions() {
        let root = folder("old");
        let data = root.join("data");
        fs::create_dir_all(&data).unwrap();
        fs::write(data.join(OLD_CHOICE), root.join("a/Notes").to_string_lossy().as_bytes()).unwrap();
        Store::open(Some(&data.join("the-book.db"))).unwrap().set_learned("A", true).unwrap();

        let library = Library::open(data.clone(), built_in).unwrap();
        let shelf = call(&library, json!({ "cmd": "shelf", "today": 0 }));
        assert_eq!(ids(&library), ["the-book", "notes"]);
        assert_eq!((&shelf["books"][0]["learned"], &shelf["preferences"]["last"]), (&json!(1), &json!("notes")));
        assert!(!data.join(OLD_CHOICE).exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_that_moved_is_shown_as_missing() {
        let root = folder("missing");
        let data = root.join("data");
        let library = Library::open(data.clone(), built_in).unwrap();
        call(&library, json!({ "cmd": "add_book", "folder": root.join("a/Notes") }));
        drop(library);
        fs::remove_dir_all(root.join("a")).unwrap();
        let library = Library::open(data.clone(), built_in).unwrap();
        assert_eq!(call(&library, json!({ "cmd": "shelf", "today": 0 }))["books"][1]["missing"], true);
        fs::write(data.join(SHELF_FILE), "{ damaged").unwrap();
        assert_eq!(ids(&Library::open(data, built_in).unwrap()), ["the-book"]);
        let _ = fs::remove_dir_all(root);
    }
}
