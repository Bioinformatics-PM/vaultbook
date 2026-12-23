//! Full-text search over chapters, sections, exercises, warnings, formulas and code.

use anyhow::Result;
use rusqlite::{Connection, params};
use serde::Serialize;

use crate::{
    book::{Book, ChapterId},
    code::escape,
    math,
    render::{Kind, Piece},
};

/// Characters that mark a match inside a snippet. No note contains them.
const OPEN: char = '\u{2}';
const CLOSE: char = '\u{3}';
const LIMIT: usize = 40;

pub struct Search(Connection);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub kind: Kind,
    pub chapter: ChapterId,
    pub anchor: String,
    /// HTML.
    pub title: String,
    /// HTML.
    pub snippet: String,
    pub depth: u8,
}

const KINDS: [(Kind, &str); 6] = [
    (Kind::Chapter, "chapter"),
    (Kind::Section, "section"),
    (Kind::Exercise, "exercise"),
    (Kind::Warning, "warning"),
    (Kind::Formula, "formula"),
    (Kind::Code, "code"),
];

impl Search {
    /// Indexes the pieces of every chapter, given in book order.
    pub fn build(book: &Book, pieces: &[Vec<Piece>]) -> Result<Self> {
        let mut db = Connection::open_in_memory()?;
        db.pragma_update(None, "journal_mode", "OFF")?;
        db.execute_batch(
            "CREATE VIRTUAL TABLE pieces USING fts5(
                 title, aliases, text, kind UNINDEXED, chapter UNINDEXED, anchor UNINDEXED, depth UNINDEXED,
                 tokenize = 'porter unicode61 remove_diacritics 2', prefix = '2 3'
             );",
        )?;
        let transaction = db.transaction()?;
        {
            let mut insert = transaction.prepare("INSERT INTO pieces VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
            for (id, chapter) in book.chapters.iter().enumerate() {
                let lead = chapter.note.abstract_text().unwrap_or_default().replace(['$', '*', '[', ']'], "");
                insert.execute(params![
                    chapter.note.title,
                    chapter.note.aliases.join(" · "),
                    lead,
                    "chapter",
                    id,
                    "",
                    1
                ])?;
                for piece in pieces.get(id).into_iter().flatten() {
                    insert.execute(params![
                        piece.title,
                        "",
                        piece.text,
                        name(piece.kind),
                        id,
                        piece.anchor,
                        piece.depth
                    ])?;
                }
            }
        }
        transaction.commit()?;
        Ok(Self(db))
    }

    /// Best matches first. The last word may be unfinished. Without a passage that has every word,
    /// passages that have some of them are returned.
    pub fn find(&self, query: &str, kind: Option<Kind>) -> Result<Vec<Hit>> {
        let words: Vec<_> = query.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        if words.is_empty() {
            return Ok(vec![]);
        }
        let terms: Vec<_> = words.iter().map(|w| format!("\"{w}\"")).collect();
        for joined in [terms.join(" "), terms.join(" OR ")] {
            let hits = self.matches(&format!("{joined}*"), &words.join(" "), kind)?;
            if !hits.is_empty() {
                return Ok(hits);
            }
        }
        Ok(vec![])
    }

    fn matches(&self, expression: &str, query: &str, kind: Option<Kind>) -> Result<Vec<Hit>> {
        // `bm25` is negative and lower is better, so a factor above 1 moves a result up.
        let mut statement = self.0.prepare_cached(&format!(
            "SELECT title, aliases, kind, chapter, anchor, depth, text, snippet(pieces, 2, '{OPEN}', '{CLOSE}', '…', 16)
             FROM pieces WHERE pieces MATCH ?1 AND (?2 IS NULL OR kind = ?2)
             ORDER BY bm25(pieces, 10.0, 8.0, 1.0)
                 * CASE kind WHEN 'chapter' THEN 2.0 ELSE 1.0 END
                 * CASE WHEN title = ?3 COLLATE NOCASE THEN 10.0 ELSE 1.0 END
             LIMIT {LIMIT}"
        ))?;
        let rows = statement.query_map(params![expression, kind.map(name), query], |row| {
            let kind: String = row.get(2)?;
            let kind = KINDS.iter().find(|(_, name)| *name == kind).map_or(Kind::Section, |(kind, _)| *kind);
            let (title, text): (String, String) = (row.get(0)?, row.get(6)?);
            let (title, snippet) = match kind {
                Kind::Formula => (math::render(&text, false), String::new()),
                _ => (escaped(&title), marked(&row.get::<_, String>(7)?)),
            };
            Ok(Hit { kind, chapter: row.get(3)?, anchor: row.get(4)?, title, snippet, depth: row.get(5)? })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

fn name(kind: Kind) -> &'static str {
    KINDS.iter().find(|(k, _)| *k == kind).map_or("section", |(_, name)| name)
}

fn escaped(text: &str) -> String {
    let mut html = String::with_capacity(text.len());
    escape(&mut html, text);
    html
}

fn marked(snippet: &str) -> String {
    escaped(snippet).replace(OPEN, "<mark>").replace(CLOSE, "</mark>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{book::tests::book, render::render};

    fn search() -> Search {
        let b = book(
            &[
                (
                    "a/Hardy-Weinberg Equilibrium.md",
                    "---\naliases: [HWE, Équilibre de Hardy-Weinberg]\n---\n> [!abstract]\n> Genotypes from alleles.\n\n## Core\n\nMating is <random>.\n\n$$p^2 + 2pq + q^2 = 1$$\n",
                ),
                (
                    "a/Inbreeding.md",
                    "## Core\n\nDeparture from Hardy-Weinberg equilibrium.\n\n```python\ndef hwe_expected(n):\n    pass\n```\n",
                ),
            ],
            "",
        );
        let pieces: Vec<_> = b.chapters.iter().map(|c| render(&b, &c.note.body, false).pieces).collect();
        Search::build(&b, &pieces).unwrap()
    }

    #[test]
    fn the_chapter_itself_comes_first() {
        let hits = search().find("hardy-weinberg equil", None).unwrap();
        assert_eq!((hits[0].kind, hits[0].chapter, hits[0].anchor.as_str()), (Kind::Chapter, 0, ""));
        assert!(hits.iter().any(|h| h.chapter == 1 && h.snippet.contains("<mark>Hardy</mark>")), "{hits:?}");
    }

    #[test]
    fn finds_aliases_without_accents_code_and_formulas() {
        let s = search();
        assert_eq!(s.find("equilibre", None).unwrap()[0].chapter, 0);
        assert_eq!(s.find("hwe_exp", Some(Kind::Code)).unwrap()[0].anchor, "code-1");
        let formula = &s.find("2pq", Some(Kind::Formula)).unwrap()[0];
        assert!(formula.title.starts_with("<math"));
    }

    #[test]
    fn odd_queries_are_safe() {
        let s = search();
        for query in ["", "  ", "\"", "* OR", "a:b NEAR(", "'); DROP TABLE pieces"] {
            s.find(query, None).unwrap();
        }
        assert!(s.find("random", None).unwrap()[0].snippet.contains("&lt;<mark>random</mark>&gt;"));
        assert_eq!(s.find("genotypes zzz", None).unwrap()[0].chapter, 0, "falls back to some of the words");
    }
}
