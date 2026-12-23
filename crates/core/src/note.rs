//! One Markdown note: its front matter, its body, and the links it contains.

use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

#[derive(Debug, Clone)]
pub struct Note {
    pub path: String,
    /// File name without extension: how other notes link to this one.
    pub title: String,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    pub prerequisites: Vec<String>,
    pub related: Vec<String>,
    pub url: Option<String>,
    pub body: String,
}

impl Note {
    pub fn parse(path: &str, text: &str) -> Self {
        let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let (front, body) = split_front_matter(&text);
        // A broken front matter must not hide the note: it is read as if it were empty.
        let meta = YamlLoader::load_from_str(front).ok().and_then(|docs| docs.into_iter().next()).unwrap_or(Yaml::Null);
        Self {
            path: path.to_owned(),
            title: Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            aliases: strings(&meta["aliases"]),
            tags: strings(&meta["tags"]),
            prerequisites: strings(&meta["prerequisites"]).iter().filter_map(|s| link_target(s)).collect(),
            related: strings(&meta["related"]).iter().filter_map(|s| link_target(s)).collect(),
            url: meta["url"].as_str().map(str::to_owned),
            body: body.to_owned(),
        }
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.iter().any(|t| t == tag)
    }

    /// Text of the first `[!abstract]` callout, as Markdown.
    pub fn abstract_text(&self) -> Option<String> {
        let mut lines = self.body.lines().skip_while(|l| !l.starts_with("> [!abstract]"));
        lines.next()?;
        let text: Vec<_> = lines.map_while(|l| l.strip_prefix('>')).map(str::trim).collect();
        Some(text.join(" ").trim().to_owned()).filter(|t| !t.is_empty())
    }
}

/// One entry of a learning path: `9. [[Title]] (L2): what the reader will be able to do.`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathItem {
    pub title: String,
    pub stage: Option<u8>,
    pub objective: Option<String>,
}

/// Entries of the `## Learning path` section of a map of content, or of its whole body without one.
pub fn learning_path(body: &str) -> Vec<PathItem> {
    let section =
        body.split_once("\n## Learning path").map_or(body, |(_, rest)| rest.split("\n## ").next().unwrap_or(rest));
    let mut stage = None;
    let mut items = vec![];
    for line in section.lines() {
        if let Some(heading) = line.strip_prefix("### ") {
            stage = heading
                .strip_prefix("Stage ")
                .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok());
        }
        let Some(rest) = list_item(line) else { continue };
        let Some(link) = rest.strip_prefix("[[").and_then(|r| r.split_once("]]")) else { continue };
        let Some(title) = link_target(rest) else { continue };
        let objective = link.1.split_once(": ").map(|(_, text)| text.trim().to_owned()).filter(|t| !t.is_empty());
        items.push(PathItem { title, stage, objective });
    }
    items
}

/// Text after the marker of a list item (`- `, `* ` or `12. `).
fn list_item(line: &str) -> Option<&str> {
    let line = line.trim_start();
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some(rest);
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    line[digits..].strip_prefix(". ").filter(|_| digits > 0)
}

/// `[[Title#Heading|shown]]` gives `Title`.
pub fn link_target(link: &str) -> Option<String> {
    let inner = link.trim().strip_prefix("[[")?.split("]]").next()?;
    let title = inner.split(['|', '#']).next()?.trim_end_matches('\\').trim();
    (!title.is_empty()).then(|| title.to_owned())
}

fn split_front_matter(text: &str) -> (&str, &str) {
    text.strip_prefix("---\n").and_then(|rest| rest.split_once("\n---\n")).unwrap_or(("", text))
}

fn strings(value: &Yaml) -> Vec<String> {
    match value {
        Yaml::String(s) => vec![s.clone()],
        Yaml::Array(items) => items.iter().filter_map(|i| i.as_str().map(str::to_owned)).collect(),
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "---\naliases:\n  - HWE\ntags: [type/concept, level/L2]\nprerequisites:\n  - \"[[Allele Frequency]]\"\n  - \"[[Chi-Square Test#Core (L1)|chi]]\"\n---\n\n# Title\n\n> [!abstract]\n> Two\n> lines.\n\nBody\n";

    #[test]
    fn reads_the_front_matter_and_the_abstract() {
        let note = Note::parse("01-Biology/Hardy-Weinberg Equilibrium.md", NOTE);
        assert_eq!(note.title, "Hardy-Weinberg Equilibrium");
        assert_eq!(note.aliases, ["HWE"]);
        assert_eq!(note.prerequisites, ["Allele Frequency", "Chi-Square Test"]);
        assert!(note.has_tag("type/concept"));
        assert_eq!(note.abstract_text().as_deref(), Some("Two lines."));
        assert!(note.body.starts_with("\n# Title"));
    }

    #[test]
    fn survives_windows_line_ends_and_missing_or_broken_front_matter() {
        assert_eq!(Note::parse("a.md", &NOTE.replace('\n', "\r\n")).aliases, ["HWE"]);
        assert_eq!(Note::parse("a.md", "Just text").body, "Just text");
        let broken = Note::parse("a.md", "---\naliases: [\n---\nText");
        assert_eq!((broken.aliases.len(), broken.body.as_str()), (0, "Text"));
    }

    #[test]
    fn reads_the_stages_of_a_learning_path() {
        let body = "- [[Not This]]\n\n## Learning path\n\nOrder: [[Neither]].\n\n### Stage 1 - Foundations (L1)\n\n1. [[Array]] (L1): use an array.\n### Stage 2 - Core\n12. [[Hash Table|Hash]]\n\n## Uses\n- [[Nor This]]\n";
        let items = learning_path(body);
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0],
            PathItem { title: "Array".into(), stage: Some(1), objective: Some("use an array.".into()) }
        );
        assert_eq!(items[1], PathItem { title: "Hash Table".into(), stage: Some(2), objective: None });
    }
}
