//! The open book: the one inside the program, or a folder of notes the reader chose.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
    thread,
};

use anyhow::{Context, Result, ensure};
use vaultbook_core::{api::Api, config::Config, source::Files};

static BUILT_IN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/book.tar.gz"));

pub struct Library {
    /// Where progress is kept, one file per book.
    data: PathBuf,
    open: RwLock<Open>,
}

#[derive(Clone)]
struct Open {
    folder: Option<PathBuf>,
    book: Arc<Api>,
}

impl Library {
    pub fn open(data: PathBuf) -> Result<Self> {
        fs::create_dir_all(&data).with_context(|| format!("cannot write in {}", data.display()))?;
        let folder = fs::read_to_string(choice(&data)).ok().map(PathBuf::from);
        // The chosen folder may have moved: the built-in book always opens.
        let open = folder
            .and_then(|folder| load(&data, Some(folder)).inspect_err(|e| eprintln!("{e:#}")).ok())
            .map_or_else(|| load(&data, None), Ok)?;
        Ok(Self { data, open: RwLock::new(open) })
    }

    pub fn book(&self) -> Arc<Api> {
        self.current().book
    }

    pub fn folder(&self) -> Option<PathBuf> {
        self.current().folder
    }

    /// Opens another folder, or the built-in book, and remembers it. On error the open book stays.
    pub fn set_folder(&self, folder: Option<PathBuf>) -> Result<()> {
        let open = load(&self.data, folder)?;
        match &open.folder {
            Some(folder) => fs::write(choice(&self.data), folder.to_string_lossy().as_bytes())?,
            None => match fs::remove_file(choice(&self.data)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            },
        }
        *self.open.write().expect("no thread panics while it holds the lock") = open;
        Ok(())
    }

    fn current(&self) -> Open {
        self.open.read().expect("no thread panics while it holds the lock").clone()
    }
}

/// File that holds the path of the chosen folder.
fn choice(data: &Path) -> PathBuf {
    data.join("vault.txt")
}

fn load(data: &Path, folder: Option<PathBuf>) -> Result<Open> {
    let built_in = || Files::from_archive(BUILT_IN);
    let files = match &folder {
        None => built_in()?,
        Some(folder) => {
            let mut files = Files::from_dir(folder)?;
            ensure!(!files.notes.is_empty(), "there are no Markdown notes in {}", folder.display());
            if files.config.is_none() {
                // A copy of the vault of the built-in book gets the settings of that book.
                files.config = built_in()?.config.filter(|text| describes(text, folder));
            }
            files
        }
    };
    let title = match &files.config {
        Some(text) => Config::parse(text)?.title,
        None => Config::default().title,
    };
    let book = Arc::new(Api::open(files, Some(&data.join(format!("{}.db", file_name(&title)))))?);
    // The first search builds the index: do it before the reader asks.
    let ahead = book.clone();
    thread::spawn(move || ahead.warm_up());
    Ok(Open { folder, book })
}

/// Whether every part named in the settings is a folder of this vault.
fn describes(settings: &str, folder: &Path) -> bool {
    Config::parse(settings)
        .is_ok_and(|c| !c.parts.is_empty() && c.parts.iter().all(|p| folder.join(&p.folder).is_dir()))
}

fn file_name(title: &str) -> String {
    let words: Vec<_> = title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { "book".to_owned() } else { words.join("-").to_lowercase() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_the_built_in_book_then_a_folder_and_remembers_it() {
        let data = std::env::temp_dir().join(format!("vaultbook-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/vault");

        let library = Library::open(data.clone()).unwrap();
        assert_eq!(library.folder(), None);
        let built_in = library.book().title().to_owned();

        library.set_folder(Some(sample.clone())).unwrap();
        assert_eq!(library.book().title(), "Bread, the book");
        assert!(data.join("bread-the-book.db").exists());
        assert!(library.set_folder(Some(data.clone())).is_err(), "a folder without notes is refused");
        assert_eq!(library.folder(), Some(sample.clone()));

        assert_eq!(Library::open(data.clone()).unwrap().folder(), Some(sample));
        library.set_folder(None).unwrap();
        assert_eq!(Library::open(data.clone()).unwrap().book().title(), built_in);
        // The books may still be building their index, and Windows does not delete open files.
        let _ = fs::remove_dir_all(data);
    }
}
