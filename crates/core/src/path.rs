//! Learning paths: what to read, in what order, to be ready for a chapter.

use std::collections::HashSet;

use crate::book::{Book, ChapterId};

/// Chapters to read before `goal`, then `goal` itself, each one after what it relies on.
///
/// A known chapter is left out, and so is everything that only it relied on. Prerequisites may form
/// loops (transcription and translation explain each other): the link that closes a loop is ignored,
/// so every chapter still appears exactly once.
pub fn to_goal(book: &Book, goal: ChapterId, known: &HashSet<ChapterId>) -> Vec<ChapterId> {
    let mut order = Order::new(book, known);
    order.visit(goal);
    order.done
}

/// Every chapter that is not known, foundations first.
pub fn whole_book(book: &Book, known: &HashSet<ChapterId>) -> Vec<ChapterId> {
    let mut order = Order::new(book, known);
    let mut all: Vec<_> = (0..book.chapters.len()).collect();
    all.sort_by_key(|&id| (book.chapters[id].stage, id));
    for id in all {
        order.visit(id);
    }
    order.done
}

struct Order<'a> {
    book: &'a Book,
    seen: HashSet<ChapterId>,
    done: Vec<ChapterId>,
}

impl<'a> Order<'a> {
    fn new(book: &'a Book, known: &HashSet<ChapterId>) -> Self {
        Self { book, seen: known.clone(), done: vec![] }
    }

    /// Depth-first, with an explicit stack: a long chain of notes must not overflow the thread's own.
    fn visit(&mut self, id: ChapterId) {
        if !self.seen.insert(id) {
            return;
        }
        let mut stack = vec![(id, self.needs(id))];
        while let Some((id, needs)) = stack.last_mut() {
            match needs.pop() {
                Some(next) if self.seen.insert(next) => {
                    let needs = self.needs(next);
                    stack.push((next, needs));
                }
                Some(_) => {}
                None => {
                    self.done.push(*id);
                    stack.pop();
                }
            }
        }
    }

    /// Prerequisites of a chapter, the one to read first at the end.
    fn needs(&self, id: ChapterId) -> Vec<ChapterId> {
        let mut needs = self.book.chapters[id].prerequisites.clone();
        needs.sort_by_key(|&p| std::cmp::Reverse((self.book.chapters[p].stage, p)));
        needs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::tests::book;

    fn graph(edges: &[(&str, &[&str])]) -> Book {
        let notes: Vec<_> = edges
            .iter()
            .map(|(title, needs)| {
                let needs: Vec<_> = needs.iter().map(|n| format!("\"[[{n}]]\"")).collect();
                (format!("{title}.md"), format!("---\nprerequisites: [{}]\n---\n", needs.join(", ")))
            })
            .collect();
        book(&notes.iter().map(|(p, b)| (p.as_str(), b.as_str())).collect::<Vec<_>>(), "")
    }

    fn titles(book: &Book, ids: &[ChapterId]) -> String {
        ids.iter().map(|&id| book.title(id)).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn prerequisites_come_first_and_known_chapters_cut_their_branch() {
        let b = graph(&[("a", &[]), ("b", &["a"]), ("c", &["b"]), ("d", &["a", "c"]), ("e", &[])]);
        let goal = b.chapter("d").unwrap();
        assert_eq!(titles(&b, &to_goal(&b, goal, &HashSet::new())), "a b c d");
        assert_eq!(titles(&b, &to_goal(&b, goal, &HashSet::from([b.chapter("c").unwrap()]))), "a d");
        assert_eq!(to_goal(&b, goal, &HashSet::from([goal])), Vec::<ChapterId>::new());
    }

    #[test]
    fn loops_are_broken_and_nothing_is_lost() {
        let b = graph(&[("a", &["c"]), ("b", &["a"]), ("c", &["b"]), ("d", &["c"])]);
        assert_eq!(titles(&b, &to_goal(&b, b.chapter("d").unwrap(), &HashSet::new())), "a b c d");
        assert_eq!(whole_book(&b, &HashSet::new()).len(), 4);
    }

    #[test]
    fn a_very_long_chain_does_not_overflow() {
        let names: Vec<_> = (0..20_000).map(|i| format!("n{i:05}")).collect();
        let notes: Vec<_> = (0..names.len())
            .map(|i| {
                (
                    format!("{}.md", names[i]),
                    names.get(i + 1).map_or(String::new(), |n| format!("---\nprerequisites: [\"[[{n}]]\"]\n---\n")),
                )
            })
            .collect();
        let b = book(&notes.iter().map(|(p, b)| (p.as_str(), b.as_str())).collect::<Vec<_>>(), "");
        assert_eq!(to_goal(&b, 0, &HashSet::new()).len(), 20_000);
    }
}
