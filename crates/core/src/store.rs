//! What the reader has done: chapters learned, exercises to review, settings, and page counts.

use std::{collections::HashMap, path::Path};

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, ToSql, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Days since 1970-01-01, in the reader's own time zone.
pub type Day = i64;

/// Days before the next review, one step further after each success.
const STEPS: [Day; 7] = [1, 3, 7, 16, 35, 80, 180];

pub struct Store(Connection);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grade {
    Missed,
    Hard,
    Good,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Review {
    pub chapter: String,
    pub exercise: u32,
    pub due: Day,
}

/// Where the reader stands in a book.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Summary {
    /// Chapters learned.
    pub learned: usize,
    /// Exercises to try again today.
    pub due: usize,
    /// Title of the chapter the book is open at.
    pub place: Option<String>,
}

impl Store {
    /// Opens the reader's file, or a store that lives in memory without one.
    pub fn open(file: Option<&Path>) -> Result<Self> {
        let db = match file {
            Some(file) => Connection::open(file)?,
            None => Connection::open_in_memory()?,
        };
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS learned (chapter TEXT PRIMARY KEY) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS reviews (
                 chapter TEXT, exercise INTEGER, step INTEGER NOT NULL, due INTEGER NOT NULL,
                 PRIMARY KEY (chapter, exercise)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS pages (
                 layout TEXT, chapter TEXT, hash TEXT NOT NULL, count INTEGER NOT NULL,
                 PRIMARY KEY (layout, chapter)
             ) WITHOUT ROWID;",
        )?;
        Ok(Self(db))
    }

    pub fn learned(&self) -> Result<Vec<String>> {
        let mut query = self.0.prepare_cached("SELECT chapter FROM learned")?;
        let rows = query.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_learned(&self, chapter: &str, learned: bool) -> Result<()> {
        let sql = if learned {
            "INSERT OR IGNORE INTO learned VALUES (?1)"
        } else {
            "DELETE FROM learned WHERE chapter = ?1"
        };
        self.0.execute(sql, [chapter])?;
        Ok(())
    }

    /// Records how an exercise went and returns the day to try it again.
    pub fn grade(&self, chapter: &str, exercise: u32, grade: Grade, today: Day) -> Result<Day> {
        let step: Option<usize> = self
            .0
            .query_row(
                "SELECT step FROM reviews WHERE chapter = ?1 AND exercise = ?2",
                params![chapter, exercise],
                |r| r.get(0),
            )
            .optional()?;
        let step = next_step(step, grade);
        let due = today + STEPS[step];
        self.0
            .execute("INSERT OR REPLACE INTO reviews VALUES (?1, ?2, ?3, ?4)", params![chapter, exercise, step, due])?;
        Ok(due)
    }

    /// Every graded exercise, the most urgent first.
    pub fn reviews(&self) -> Result<Vec<Review>> {
        let mut query =
            self.0.prepare_cached("SELECT chapter, exercise, due FROM reviews ORDER BY due, chapter, exercise")?;
        let rows = query.query_map([], |r| Ok(Review { chapter: r.get(0)?, exercise: r.get(1)?, due: r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn summary(&self, today: Day) -> Result<Summary> {
        let count = |sql, params: &[&dyn ToSql]| self.0.query_row(sql, params, |r| r.get(0));
        Ok(Summary {
            learned: count("SELECT count(*) FROM learned", &[])?,
            due: count("SELECT count(*) FROM reviews WHERE due <= ?1", &[&today])?,
            place: self.settings()?.get("place").and_then(|p| Some(p.get("chapter")?.as_str()?.to_owned())),
        })
    }

    pub fn settings(&self) -> Result<HashMap<String, Value>> {
        let mut query = self.0.prepare_cached("SELECT key, value FROM settings")?;
        let rows = query.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut settings = HashMap::new();
        for row in rows {
            let (key, value) = row?;
            settings.insert(key, serde_json::from_str(&value)?);
        }
        Ok(settings)
    }

    pub fn set(&self, key: &str, value: &Value) -> Result<()> {
        self.0.execute("INSERT OR REPLACE INTO settings VALUES (?1, ?2)", params![key, value.to_string()])?;
        Ok(())
    }

    /// Page counts measured under a layout: chapter -> (content hash, pages).
    pub fn pages(&self, layout: &str) -> Result<HashMap<String, (String, u32)>> {
        let mut query = self.0.prepare_cached("SELECT chapter, hash, count FROM pages WHERE layout = ?1")?;
        let rows = query.query_map([layout], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_pages<'a>(
        &mut self,
        layout: &str,
        pages: impl IntoIterator<Item = (&'a str, &'a str, u32)>,
    ) -> Result<()> {
        let transaction = self.0.transaction()?;
        {
            let mut insert = transaction.prepare_cached("INSERT OR REPLACE INTO pages VALUES (?1, ?2, ?3, ?4)")?;
            for (chapter, hash, count) in pages {
                insert.execute(params![layout, chapter, hash, count])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }
}

fn next_step(step: Option<usize>, grade: Grade) -> usize {
    match grade {
        Grade::Missed => 0,
        Grade::Hard => step.unwrap_or(0),
        Grade::Good => step.map_or(1, |s| s + 1).min(STEPS.len() - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviews_space_out_and_start_again_after_a_miss() {
        let store = Store::open(None).unwrap();
        let grades = [Grade::Good, Grade::Good, Grade::Hard, Grade::Missed, Grade::Hard, Grade::Good];
        let days: Vec<_> = grades.iter().map(|g| store.grade("A", 1, *g, 100).unwrap() - 100).collect();
        assert_eq!(days, [3, 7, 7, 1, 1, 3]);
        for _ in 0..20 {
            store.grade("A", 1, Grade::Good, 100).unwrap();
        }
        store.grade("B", 2, Grade::Missed, 100).unwrap();
        let reviews: Vec<_> = store.reviews().unwrap().into_iter().map(|r| (r.chapter, r.exercise, r.due)).collect();
        assert_eq!(reviews, [("B".to_owned(), 2, 101), ("A".to_owned(), 1, 280)]);
    }

    #[test]
    fn progress_survives_a_restart() {
        let file = std::env::temp_dir().join(format!("vaultbook-store-{}.db", std::process::id()));
        {
            let mut store = Store::open(Some(&file)).unwrap();
            store.set_learned("A", true).unwrap();
            store.set_learned("B", true).unwrap();
            store.set_learned("B", false).unwrap();
            store.set("theme", &Value::from("night")).unwrap();
            store.save_pages("x", [("A", "h", 12)]).unwrap();
        }
        let store = Store::open(Some(&file)).unwrap();
        assert_eq!(store.learned().unwrap(), ["A"]);
        assert_eq!(store.settings().unwrap()["theme"], "night");
        assert_eq!(store.pages("x").unwrap()["A"], ("h".to_owned(), 12));
        assert!(store.pages("y").unwrap().is_empty());
        store.set("place", &serde_json::json!({ "chapter": "A", "block": 3 })).unwrap();
        store.grade("A", 1, Grade::Missed, 10).unwrap();
        let summary = |today| store.summary(today).unwrap();
        assert_eq!(summary(11), Summary { learned: 1, due: 1, place: Some("A".to_owned()) });
        assert_eq!(summary(10).due, 0);
        drop(store);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", file.display()));
        }
    }
}
