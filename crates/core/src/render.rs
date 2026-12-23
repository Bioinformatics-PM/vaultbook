//! Markdown to the HTML of a chapter, and the searchable pieces found on the way.

use std::collections::HashMap;

use base64::{Engine, engine::general_purpose::STANDARD};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};

use crate::{
    book::{Book, Target},
    code::{self, escape},
    math, source,
};

/// Reading depths: 1 is "Essentials", 2 is "Full", 3 is "Deep".
pub type Depth = u8;

#[derive(Debug, Default)]
pub struct Page {
    pub html: String,
    pub pieces: Vec<Piece>,
    pub stats: Stats,
}

/// A line of Markdown, without the paragraph around it.
pub fn inline(book: &Book, text: &str) -> String {
    let html = render(book, text, false).html;
    html.strip_prefix("<p>").and_then(|h| h.strip_suffix("</p>")).map_or(html.clone(), str::to_owned)
}

/// Something a search can land on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub kind: Kind,
    /// `id` of the element in the page.
    pub anchor: String,
    pub title: String,
    /// Plain text, or the LaTeX source of a formula.
    pub text: String,
    pub depth: Depth,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Chapter,
    Section,
    Exercise,
    Warning,
    Formula,
    Code,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Stats {
    /// Words to read at each depth, code and exercises left out.
    pub words: [usize; 3],
    pub exercises: usize,
}

/// Renders the body of a note. `colours` can be turned off when only the pieces matter: it is most of the work.
pub fn render(book: &Book, body: &str, colours: bool) -> Page {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH
        | Options::ENABLE_WIKILINKS;
    let mut renderer = Renderer {
        book,
        colours,
        events: Parser::new_ext(body, options).collect(),
        at: 0,
        out: String::with_capacity(body.len() * 3),
        text: vec![String::new()],
        depth: 1,
        page: Page::default(),
        section: None,
        ids: HashMap::new(),
        notes: vec![],
        definitions: HashMap::new(),
        cell: "td",
    };
    renderer.blocks(None);
    renderer.finish()
}

struct Renderer<'a> {
    book: &'a Book,
    colours: bool,
    events: Vec<Event<'a>>,
    at: usize,
    out: String,
    /// Plain text of what is being read. A box collects its own, on top of the text around it.
    text: Vec<String>,
    depth: Depth,
    page: Page,
    section: Option<Section>,
    ids: HashMap<String, usize>,
    /// Footnote labels, in order of first use.
    notes: Vec<String>,
    definitions: HashMap<String, String>,
    /// Element of a table cell: `th` in the first row, `td` below.
    cell: &'static str,
}

/// A second-level section being written.
struct Section {
    anchor: String,
    title: String,
    /// Where its content starts in the output, after the heading.
    start: usize,
    /// Output before the section, put back when it closes.
    before: String,
    /// Smallest depth of its exercises: a section never outlives them.
    exercises: Option<Depth>,
}

/// First line of an Obsidian callout: `> [!kind]- Title`.
struct Callout {
    kind: String,
    /// HTML.
    title: String,
    /// The title as plain text.
    name: String,
    /// The text goes on in the paragraph that held the title.
    more: bool,
}

impl<'a> Renderer<'a> {
    fn finish(mut self) -> Page {
        self.close_section();
        self.sources();
        self.page.html = self.out;
        self.page
    }

    fn peek(&self) -> Option<&Event<'a>> {
        self.events.get(self.at)
    }

    fn next(&mut self) -> Option<Event<'a>> {
        let event = self.events.get(self.at)?.clone();
        self.at += 1;
        Some(event)
    }

    fn push(&mut self, html: &str) {
        self.out.push_str(html);
    }

    fn say(&mut self, text: &str) {
        if let Some(buffer) = self.text.last_mut() {
            buffer.push_str(text);
        }
    }

    /// Renders up to the end of `until`, or to the end of the note.
    fn blocks(&mut self, until: Option<TagEnd>) {
        while let Some(event) = self.next() {
            match event {
                Event::End(end) if Some(end) == until => return,
                Event::End(end) => self.end(end),
                Event::Start(tag) => self.start(tag),
                other => self.inline(other),
            }
        }
    }

    /// Renders `f` in a buffer of its own and returns it.
    fn aside(&mut self, f: impl FnOnce(&mut Self)) -> String {
        let before = std::mem::take(&mut self.out);
        f(self);
        std::mem::replace(&mut self.out, before)
    }

    fn start(&mut self, tag: Tag<'a>) {
        match tag {
            Tag::Heading { level, .. } => self.heading(level),
            Tag::BlockQuote(_) => self.quote(),
            Tag::CodeBlock(kind) => self.code(&kind),
            Tag::Paragraph if self.image_is_alone() => self.figure(),
            Tag::Paragraph => self.push("<p>"),
            Tag::List(None) => self.push("<ul>"),
            Tag::List(Some(1)) => self.push("<ol>"),
            Tag::List(Some(n)) => self.push(&format!("<ol start=\"{n}\">")),
            Tag::Item if matches!(self.peek(), Some(Event::TaskListMarker(_))) => self.push("<li class=\"task\">"),
            Tag::Item => self.push("<li>"),
            Tag::Table(_) => self.push("<div class=\"table\"><table>"),
            Tag::TableHead => {
                self.cell = "th";
                self.push("<thead><tr>");
            }
            Tag::TableRow => self.push("<tr>"),
            Tag::TableCell => self.push(&format!("<{}>", self.cell)),
            Tag::Emphasis => self.push("<em>"),
            Tag::Strong => self.push("<strong>"),
            Tag::Link { link_type, dest_url, .. } => self.link(link_type, &dest_url),
            Tag::Image { dest_url, .. } => self.image(&dest_url, false),
            Tag::FootnoteDefinition(label) => {
                self.text.push(String::new());
                let html = self.aside(|r| r.blocks(Some(TagEnd::FootnoteDefinition)));
                self.text.pop();
                self.definitions.insert(label.into_string(), html);
            }
            _ => {}
        }
    }

    fn end(&mut self, end: TagEnd) {
        match end {
            TagEnd::Paragraph => self.push("</p>"),
            TagEnd::List(ordered) => self.push(if ordered { "</ol>" } else { "</ul>" }),
            TagEnd::Item => self.push("</li>"),
            TagEnd::Table => self.push("</tbody></table></div>"),
            TagEnd::TableHead => {
                self.cell = "td";
                self.push("</tr></thead><tbody>");
            }
            TagEnd::TableRow => self.push("</tr>"),
            TagEnd::TableCell => self.push(&format!("</{}>", self.cell)),
            TagEnd::Emphasis => self.push("</em>"),
            TagEnd::Strong => self.push("</strong>"),
            _ => {}
        }
        if matches!(end, TagEnd::Paragraph | TagEnd::Item | TagEnd::TableCell) {
            self.say(" ");
        }
    }

    fn inline(&mut self, event: Event<'a>) {
        match event {
            Event::Text(text) => {
                // A percent sign stays on the line of its number.
                escape(&mut self.out, &text.replace(" %", "\u{a0}%"));
                self.say(&text);
            }
            Event::Code(text) => {
                self.push("<code>");
                escape(&mut self.out, &text);
                self.push("</code>");
                self.say(&text);
            }
            Event::InlineMath(tex) => {
                // A line must not break between a formula and the signs that touch it.
                let mark = self.take_punctuation();
                let opened = self.out.ends_with('(');
                if opened {
                    self.out.pop();
                }
                let together = opened || !mark.is_empty();
                if together {
                    self.push("<span class=\"nb\">");
                }
                if opened {
                    self.push("(");
                }
                self.push("<span class=\"m\" data-tex=\"");
                escape(&mut self.out, &tex);
                self.push("\">");
                self.push(&math::render(&tex, false));
                self.push("</span>");
                self.say(&math::readable(&tex));
                self.push(&mark);
                self.say(&mark);
                if together {
                    self.push("</span>");
                }
            }
            Event::DisplayMath(tex) => {
                let anchor = self.id("eq");
                self.push(&format!("<span class=\"eq\" id=\"{anchor}\" data-tex=\""));
                escape(&mut self.out, tex.trim());
                self.push("\">");
                self.push(&math::render(&tex, true));
                self.push("</span>");
                self.piece(Kind::Formula, anchor, math::readable(&tex), tex.into_string());
            }
            // Raw HTML is shown, not run. Only line breaks go through.
            Event::Html(html) | Event::InlineHtml(html) => match html.trim() {
                "<br>" | "<br/>" | "<br />" => self.push("<br>"),
                _ => {
                    escape(&mut self.out, &html);
                    self.say(&html);
                }
            },
            Event::SoftBreak => {
                self.push("\n");
                self.say(" ");
            }
            Event::HardBreak => {
                self.push("<br>");
                self.say(" ");
            }
            Event::Rule => self.push("<hr>"),
            Event::TaskListMarker(_) => {}
            Event::FootnoteReference(label) => {
                let number = self.notes.iter().position(|l| *l == *label).unwrap_or_else(|| {
                    self.notes.push(label.to_string());
                    self.notes.len() - 1
                }) + 1;
                self.push(&format!("<sup><a class=\"fn\" href=\"#fn-{number}\">{number}</a></sup>"));
            }
            Event::Start(_) | Event::End(_) => {}
        }
    }

    /// Removes and returns the punctuation that starts the next piece of text.
    fn take_punctuation(&mut self) -> String {
        let Some(Event::Text(text)) = self.events.get_mut(self.at) else { return String::new() };
        let end = text.find(|c| !matches!(c, ',' | '.' | ';' | ':' | ')' | '!' | '?')).unwrap_or(text.len());
        let mark = text[..end].to_owned();
        if end > 0 {
            *text = text[end..].to_owned().into();
        }
        mark
    }

    // Sections ------------------------------------------------------------------------------------

    fn heading(&mut self, level: HeadingLevel) {
        let outer = self.text.pop().unwrap_or_default();
        self.text.push(String::new());
        let html = self.aside(|r| r.blocks(Some(TagEnd::Heading(level))));
        let title = self.text.pop().unwrap_or_default().trim().to_owned();
        self.text.push(outer);
        match level {
            // The chapter opening already shows the title.
            HeadingLevel::H1 => {}
            HeadingLevel::H2 => {
                self.close_section();
                let (name, note_level) = split_level(&title);
                self.depth = self.depth_of(name, note_level);
                let anchor = self.named_id(&slug(&title));
                let shown = self.book.config.headings.get(name).map_or(name, String::as_str).to_owned();
                let before = std::mem::take(&mut self.out);
                self.push("<h2>");
                escape(&mut self.out, &shown);
                self.push("</h2>");
                let start = self.out.len();
                self.section = Some(Section { anchor, title: shown, start, before, exercises: None });
            }
            _ => {
                let anchor = self.named_id(&slug(&title));
                let tag = if level == HeadingLevel::H3 { "h3" } else { "h4" };
                self.push(&format!("<{tag} id=\"{anchor}\">{html}</{tag}>"));
                self.say(&title);
                self.say(". ");
            }
        }
    }

    /// Which depth shows a section: the book settings decide, then the level written in its title.
    fn depth_of(&self, name: &str, level: Option<&str>) -> Depth {
        let depth = &self.book.config.depth;
        if depth.essentials.iter().any(|t| t == name) {
            1
        } else if depth.deep.iter().any(|t| t == name) || matches!(level, Some("L3" | "M1")) {
            3
        } else if depth.essentials.is_empty() {
            1
        } else {
            2
        }
    }

    fn close_section(&mut self) {
        let text = self.text.last_mut().map(std::mem::take).unwrap_or_default();
        self.count(&text);
        let Some(section) = self.section.take() else {
            // What comes before the first section introduces the chapter.
            self.piece(Kind::Chapter, String::new(), String::new(), text);
            return;
        };
        let content = std::mem::replace(&mut self.out, section.before);
        if content[section.start..].trim().is_empty() {
            return;
        }
        let depth = section.exercises.unwrap_or(self.depth);
        self.push(&format!("<section id=\"{}\" data-depth=\"{depth}\">", section.anchor));
        self.push(&content);
        self.push("</section>");
        if !text.trim().is_empty() {
            self.depth = depth;
            self.piece(Kind::Section, section.anchor, section.title, text);
        }
        self.depth = 1;
    }

    /// Footnotes, numbered in order of appearance, as the last section.
    fn sources(&mut self) {
        let notes = std::mem::take(&mut self.notes);
        if !notes.iter().any(|label| self.definitions.contains_key(label)) {
            return;
        }
        let title = self.book.config.headings.get("References").map_or("References", String::as_str).to_owned();
        self.push("<section class=\"sources\" id=\"references\" data-depth=\"1\"><h2>");
        escape(&mut self.out, &title);
        self.push("</h2><ol>");
        for (i, label) in notes.iter().enumerate() {
            let html = self.definitions.remove(label).unwrap_or_default();
            self.push(&format!("<li id=\"fn-{}\">{html}</li>", i + 1));
        }
        self.push("</ol></section>");
    }

    // Boxes ---------------------------------------------------------------------------------------

    fn quote(&mut self) {
        let Some(callout) = self.callout() else {
            self.push("<blockquote>");
            self.blocks(Some(TagEnd::BlockQuote(None)));
            self.push("</blockquote>");
            return;
        };
        match callout.kind.as_str() {
            "question" | "help" | "faq" => self.exercise(&callout),
            "abstract" | "summary" | "tldr" => {
                self.push("<div class=\"box lead\">");
                self.callout_body(&callout);
                self.push("</div>");
            }
            kind => {
                let class = match kind {
                    "warning" | "caution" | "attention" | "danger" | "error" | "bug" | "failure" => "warning",
                    "example" => "example",
                    "tip" | "hint" | "important" if callout.name.starts_with("In plain words") => "plain",
                    "tip" | "hint" | "important" => "tip",
                    _ => "info",
                };
                let anchor = self.id(class);
                self.push(&format!("<div class=\"box {class}\" id=\"{anchor}\"><h4>"));
                self.push(&callout.title);
                self.push("</h4>");
                self.text.push(String::new());
                self.callout_body(&callout);
                self.push("</div>");
                let text = self.text.pop().unwrap_or_default();
                if class == "warning" {
                    self.count(&text);
                    self.piece(Kind::Warning, anchor, callout.name, text);
                } else {
                    self.say(&text);
                }
            }
        }
    }

    /// An exercise, with the solution that follows it folded away.
    fn exercise(&mut self, callout: &Callout) {
        self.page.stats.exercises += 1;
        let number = self.page.stats.exercises;
        let title = callout.name.as_str();
        let (name, details) = title.strip_suffix(')').and_then(|t| t.rsplit_once(" (")).unwrap_or((title, ""));
        let level = details.split(", ").next().unwrap_or_default();
        let outer = self.depth;
        self.depth = match level {
            "L3" | "M1" => 3,
            "L2" if self.has_first_level() => 2,
            _ => 1,
        };
        let depth = self.depth;
        if let Some(section) = &mut self.section {
            section.exercises = Some(section.exercises.map_or(depth, |d| d.min(depth)));
        }
        let anchor = format!("ex-{number}");
        self.push(&format!(
            "<div class=\"box exercise\" id=\"{anchor}\" data-ex=\"{number}\" data-depth=\"{depth}\"><h4>"
        ));
        escape(&mut self.out, name);
        if !details.is_empty() {
            self.push("<small>");
            escape(&mut self.out, &details.replace(", ", " · "));
            self.push("</small>");
        }
        self.push("</h4>");
        self.text.push(String::new());
        self.callout_body(callout);
        let text = self.text.pop().unwrap_or_default();
        let from = self.at;
        if matches!(self.peek(), Some(Event::Start(Tag::BlockQuote(_)))) {
            self.at += 1;
            match self.callout() {
                Some(solution) if solution.kind == "success" => {
                    self.text.push(String::new());
                    let html = self.aside(|r| r.callout_body(&solution));
                    self.text.pop();
                    self.push("<button class=\"show\">Show the solution</button><template>");
                    self.push(&html);
                    self.push("</template>");
                }
                _ => self.at = from,
            }
        }
        self.push("</div>");
        self.piece(Kind::Exercise, anchor, name.to_owned(), text);
        self.depth = outer;
    }

    /// Whether the chapter has first-level exercises, which are then the essential ones.
    fn has_first_level(&self) -> bool {
        self.page.pieces.iter().any(|p| p.kind == Kind::Exercise && p.depth == 1)
    }

    /// Reads the first line of a callout. Leaves the position untouched on an ordinary quote.
    fn callout(&mut self) -> Option<Callout> {
        let [Event::Start(Tag::Paragraph), Event::Text(open), Event::Text(kind), Event::Text(close)] =
            self.events.get(self.at..self.at + 4)?
        else {
            return None;
        };
        let kind = kind.strip_prefix('!').filter(|_| **open == *"[" && **close == *"]")?.to_lowercase();
        self.at += 4;
        self.text.push(String::new());
        let mut more = false;
        let title = self.aside(|r| {
            while let Some(event) = r.next() {
                match event {
                    Event::SoftBreak | Event::HardBreak => {
                        more = true;
                        break;
                    }
                    Event::End(TagEnd::Paragraph) => break,
                    Event::Start(tag) => r.start(tag),
                    Event::End(end) => r.end(end),
                    other => r.inline(other),
                }
            }
        });
        let name = self.text.pop().unwrap_or_default();
        let clean = |t: &str| match t.trim_start_matches(['-', '+']).trim() {
            "" => capitalized(&kind),
            t => t.to_owned(),
        };
        Some(Callout { title: clean(&title), name: clean(&name), kind, more })
    }

    fn callout_body(&mut self, callout: &Callout) {
        if callout.more {
            // The text follows the title without a blank line: its paragraph is already open.
            if self.image_is_alone() {
                self.figure();
            } else {
                self.push("<p>");
            }
        }
        self.blocks(Some(TagEnd::BlockQuote(None)));
    }

    // Code, figures and links -----------------------------------------------------------------------

    fn code(&mut self, kind: &CodeBlockKind<'a>) {
        let language = language(kind);
        let source = self.code_text();
        if language == "mermaid" {
            let anchor = self.id("fig");
            self.push(&format!("<figure class=\"diagram\" id=\"{anchor}\"><pre>"));
            escape(&mut self.out, source.trim_end());
            self.push("</pre></figure>");
            return;
        }
        let is_output = language.is_empty() || language == "text";
        let label = match language.as_str() {
            "" | "text" => "Text".to_owned(),
            "yaml" | "json" | "toml" | "r" | "c" => language.to_uppercase(),
            other => capitalized(other),
        };
        let anchor = self.id("code");
        self.push(&format!("<div class=\"code\" id=\"{anchor}\">"));
        if !is_output {
            self.push(&format!("<div class=\"bar\"><b>{label}</b><button class=\"copy\">Copy</button></div>"));
        }
        self.source(&source, &language);
        // What a program prints belongs with the program.
        if !is_output
            && let Some(Event::Start(Tag::CodeBlock(next))) = self.peek()
            && self::language(next) == "text"
        {
            self.next();
            let output = self.code_text();
            self.push("<div class=\"bar\"><b>Output</b></div>");
            self.source(&output, "text");
        }
        self.push("</div>");
        if !is_output {
            let title = code_title(&source);
            self.piece(Kind::Code, anchor, title, source);
        }
    }

    fn source(&mut self, source: &str, language: &str) {
        self.push("<pre>");
        if self.colours {
            self.push(&code::highlight(source.trim_end_matches('\n'), language));
        }
        self.push("</pre>");
    }

    fn code_text(&mut self) -> String {
        let mut text = String::new();
        while let Some(event) = self.next() {
            match event {
                Event::Text(t) => text.push_str(&t),
                Event::End(TagEnd::CodeBlock) => break,
                _ => {}
            }
        }
        text
    }

    /// A paragraph that is only an image.
    fn figure(&mut self) {
        if let Some(Event::Start(Tag::Image { dest_url, .. })) = self.next() {
            self.image(&dest_url, true);
        }
        self.next();
    }

    /// Whether the rest of the paragraph is an image and nothing else.
    fn image_is_alone(&self) -> bool {
        let rest = &self.events[self.at..];
        matches!(rest.first(), Some(Event::Start(Tag::Image { .. })))
            && rest
                .iter()
                .position(|e| matches!(e, Event::End(TagEnd::Image)))
                .is_some_and(|end| matches!(rest.get(end + 1), Some(Event::End(TagEnd::Paragraph))))
    }

    /// An embedded image. It travels inside the page, so a chapter never waits for another file.
    fn image(&mut self, dest: &str, alone: bool) {
        while let Some(event) = self.next() {
            if event == Event::End(TagEnd::Image) {
                break;
            }
        }
        let name = dest.rsplit('/').next().unwrap_or(dest).trim_end_matches('\\');
        let mut alt = String::new();
        escape(&mut alt, &name.rsplit_once('.').map_or(name, |(stem, _)| stem).replace(['-', '_'], " "));
        let (Some(bytes), Some(mime)) = (self.book.assets.get(name), source::image_type(name)) else {
            self.push(&format!("<span class=\"missing\">Missing image: {alt}</span>"));
            return;
        };
        let size = svg_size(bytes).map_or(String::new(), |(w, h)| format!(" width=\"{w}\" height=\"{h}\""));
        let image = format!("<img src=\"data:{mime};base64,{}\" alt=\"{alt}\"{size}>", STANDARD.encode(bytes));
        if alone {
            let anchor = self.id("fig");
            self.push(&format!("<figure id=\"{anchor}\">{image}</figure>"));
        } else {
            self.push(&image);
        }
    }

    fn link(&mut self, kind: LinkType, dest: &str) {
        self.text.push(String::new());
        let mut html = self.aside(|r| r.blocks(Some(TagEnd::Link)));
        let mut text = self.text.pop().unwrap_or_default();
        let LinkType::WikiLink { has_pothole } = kind else {
            self.say(&text);
            self.external(Some(dest), &html);
            return;
        };
        let dest = dest.trim_end_matches('\\');
        let (title, heading) = dest.split_once('#').unwrap_or((dest, ""));
        let title = title.trim();
        if !has_pothole {
            // `[[Title#Heading]]` reads "Title", and `[[#Heading]]` reads "Heading".
            text = if title.is_empty() { split_level(heading).0 } else { title }.to_owned();
            html.clear();
            escape(&mut html, &text);
        }
        self.say(&text);
        let at = slug(heading.rsplit('#').next().unwrap_or(heading));
        let book = self.book;
        match book.target(title) {
            _ if title.is_empty() => self.push(&format!("<a class=\"ref\" href=\"#{at}\">{html}</a>")),
            Some(Target::Chapter(id)) => {
                self.push("<a class=\"ref\" href=\"#\" data-to=\"");
                escape(&mut self.out, book.title(*id));
                self.push(&format!("\" data-at=\"{at}\">{html}</a>"));
            }
            Some(Target::Section(part, section)) => {
                self.push(&format!(
                    "<a class=\"ref\" href=\"#\" data-part=\"{part}\" data-section=\"{section}\">{html}</a>"
                ));
            }
            Some(Target::Part(part)) => {
                self.push(&format!("<a class=\"ref\" href=\"#\" data-part=\"{part}\">{html}</a>"))
            }
            Some(Target::Reference(url)) => self.external(url.as_deref(), &html),
            None => self.push(&format!("<span class=\"later\">{html}</span>")),
        }
    }

    /// A link that leaves the book. Anything but a web or mail address is left as text.
    fn external(&mut self, url: Option<&str>, html: &str) {
        match url.filter(|u| ["https://", "http://", "mailto:"].iter().any(|scheme| u.starts_with(scheme))) {
            Some(url) => {
                self.push("<a class=\"ext\" href=\"");
                escape(&mut self.out, url);
                self.push(&format!("\">{html}</a>"));
            }
            None => self.push(&format!("<cite>{html}</cite>")),
        }
    }

    // Helpers ---------------------------------------------------------------------------------------

    fn count(&mut self, text: &str) {
        let words = text.split_whitespace().count();
        for (depth, total) in (1..).zip(&mut self.page.stats.words) {
            if self.depth <= depth {
                *total += words;
            }
        }
    }

    fn piece(&mut self, kind: Kind, anchor: String, title: String, text: String) {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        self.page.pieces.push(Piece { kind, anchor, title, text, depth: self.depth });
    }

    /// `eq-1`, `eq-2`...
    fn id(&mut self, prefix: &str) -> String {
        let n = self.ids.entry(prefix.to_owned()).or_default();
        *n += 1;
        format!("{prefix}-{n}")
    }

    /// The name itself, then `name-2` if it is taken.
    fn named_id(&mut self, name: &str) -> String {
        let n = self.ids.entry(format!("#{name}")).or_default();
        *n += 1;
        if *n == 1 { name.to_owned() } else { format!("{name}-{n}") }
    }
}

/// `Core (L2)` gives `Core` and `L2`.
fn split_level(title: &str) -> (&str, Option<&str>) {
    let level = title.strip_suffix(')').and_then(|t| t.rsplit_once(" ("));
    match level {
        Some((name, level)) if ["L1", "L2", "L3", "M1"].contains(&level) => (name, Some(level)),
        _ => (title, None),
    }
}

/// `Core (L2)` gives `core-l2`. Links and headings go through the same function, so they meet.
fn slug(title: &str) -> String {
    let words: Vec<_> = title.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.join("-").to_lowercase()
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map_or(String::new(), |first| first.to_uppercase().chain(chars).collect())
}

fn language(kind: &CodeBlockKind) -> String {
    match kind {
        CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or_default().to_lowercase(),
        CodeBlockKind::Indented => String::new(),
    }
}

/// What a block of code is about: its first definition, or its first line that does something.
fn code_title(source: &str) -> String {
    let line = |wanted: fn(&str) -> bool| source.lines().map(str::trim).find(|l| wanted(l));
    line(|l| l.starts_with("def ") || l.starts_with("class "))
        .or_else(|| line(|l| !l.is_empty() && !["import ", "from ", "#"].iter().any(|p| l.starts_with(p))))
        .unwrap_or_default()
        .trim_end_matches(':')
        .to_owned()
}

/// Width and height of an SVG, from its attributes or its view box: pages are cut before images load.
fn svg_size(bytes: &[u8]) -> Option<(f32, f32)> {
    let head = std::str::from_utf8(bytes).ok()?;
    let root = &head[head.find("<svg")?..];
    let root = &root[..root.find('>')?];
    let attribute = |name: &str| {
        let value = &root[root.find(&format!(" {name}="))? + name.len() + 2..];
        let quote = value.chars().next()?;
        value[1..].split(quote).next()
    };
    let number = |name| attribute(name)?.trim_end_matches("px").parse().ok();
    number("width").zip(number("height")).or_else(|| {
        let numbers: Vec<f32> = attribute("viewBox")?.split([' ', ',']).filter_map(|n| n.parse().ok()).collect();
        numbers.get(2).copied().zip(numbers.get(3).copied())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::tests::book;

    const CONFIG: &str = "exclude = [\"90-Sources\"]\n[depth]\nessentials = [\"Definition\", \"Core\"]\n[headings]\n\"Exercises\" = \"Your turn\"\n";

    fn page(body: &str) -> Page {
        let b = book(
            &[
                ("01-Life/Cell.md", ""),
                ("01-Life/01-Dna/Dna.md", "---\ntags: [type/moc]\n---\n"),
                ("01-Life/01-Dna/Gene.md", ""),
                ("90-Sources/Paper.md", "---\nurl: https://example.org/?a=1&b=2\n---\n"),
                ("90-Sources/Print.md", ""),
            ],
            CONFIG,
        );
        render(&b, body, true)
    }

    #[test]
    fn sections_carry_their_depth_and_printed_title() {
        let p = page(
            "# T\n\n> [!abstract]\n> Lead.\n\n## Core (L2)\n\nOne two.\n\n## Why\n\nThree.\n\n## Advanced (L3)\n\nFour.\n\n## Empty\n",
        );
        assert!(
            p.html.starts_with("\n<div class=\"box lead\"><p>Lead.</p></div>")
                || p.html.starts_with("<div class=\"box lead\"><p>Lead.</p></div>"),
            "{}",
            p.html
        );
        assert!(
            p.html.contains("<section id=\"core-l2\" data-depth=\"1\"><h2>Core</h2><p>One two.</p></section>"),
            "{}",
            p.html
        );
        assert!(p.html.contains("<section id=\"why\" data-depth=\"2\">"));
        assert!(p.html.contains("<section id=\"advanced-l3\" data-depth=\"3\">"));
        assert!(!p.html.contains("Empty"));
        assert_eq!(p.stats.words, [3, 4, 5]);
    }

    #[test]
    fn an_exercise_hides_its_solution() {
        let p = page(
            "## Exercises\n\n> [!question] Exercise 1 (L2, Python)\n> Do $x$.\n\n> [!success]- Solution\n> ```python\n> x = 1\n> ```\n\n> [!question] Exercise 2 (L3)\n> More.\n",
        );
        assert!(p.html.contains("<h2>Your turn</h2><div class=\"box exercise\" id=\"ex-1\" data-ex=\"1\" data-depth=\"1\"><h4>Exercise 1<small>L2 · Python</small></h4><p>Do "), "{}", p.html);
        assert!(p.html.contains("<button class=\"show\">Show the solution</button><template><div class=\"code\""));
        assert!(p.html.contains("id=\"ex-2\" data-ex=\"2\" data-depth=\"3\""));
        assert_eq!(p.html.matches("<template>").count(), 1);
        assert_eq!(p.stats.exercises, 2);
        assert_eq!(p.pieces.iter().filter(|p| p.kind == Kind::Exercise).count(), 2);
    }

    #[test]
    fn boxes_keep_formulas_in_their_title() {
        let p = page("> [!warning] \"$x$ is **big**\"\n> No.\n\n> [!tip]\n> Yes, 10 %.\n\n> Just a quote.\n");
        assert!(
            p.html.contains("<div class=\"box warning\" id=\"warning-1\"><h4>&quot;<span class=\"m\" data-tex=\"x\">"),
            "{}",
            p.html
        );
        assert!(p.html.contains("<h4>Tip</h4><p>Yes, 10\u{a0}%.</p>"));
        assert!(p.html.contains("<blockquote><p>Just a quote.</p></blockquote>"));
        let warning = p.pieces.iter().find(|p| p.kind == Kind::Warning).unwrap();
        assert_eq!((warning.title.as_str(), warning.text.as_str()), ("\"x is big\"", "No."));
    }

    #[test]
    fn links_lead_to_chapters_sections_and_sources() {
        let p = page(
            "[[Gene#Core (L1)|genes]] [[gene]] [[Dna]] [[Paper]] [[Print]] [[Unwritten]] [[#Why]] [x](javascript:alert(1)) [y](https://example.org)\n\n| a |\n|---|\n| [[Gene\\|g]] |\n",
        );
        for expected in [
            "<a class=\"ref\" href=\"#\" data-to=\"Gene\" data-at=\"core-l1\">genes</a>",
            "<a class=\"ref\" href=\"#\" data-to=\"Gene\" data-at=\"\">gene</a>",
            "<a class=\"ref\" href=\"#\" data-part=\"0\" data-section=\"0\">Dna</a>",
            "<a class=\"ext\" href=\"https://example.org/?a=1&amp;b=2\">Paper</a>",
            "<cite>Print</cite>",
            "<span class=\"later\">Unwritten</span>",
            "<a class=\"ref\" href=\"#why\">Why</a>",
            "<cite>x</cite>",
            "<a class=\"ext\" href=\"https://example.org\">y</a>",
            "<td><a class=\"ref\" href=\"#\" data-to=\"Gene\" data-at=\"\">g</a></td>",
        ] {
            assert!(p.html.contains(expected), "{expected}\n{}", p.html);
        }
    }

    #[test]
    fn notes_are_numbered_by_first_use_and_come_last() {
        let p = page(
            "A[^b] B[^a] C[^b].\n\n## References\n\n[^a]: [[Paper]], ch. 1.\n[^b]: Second.\n\n## After\n\nText.\n",
        );
        assert!(p.html.contains("A<sup><a class=\"fn\" href=\"#fn-1\">1</a></sup> B<sup><a class=\"fn\" href=\"#fn-2\">2</a></sup> C<sup><a class=\"fn\" href=\"#fn-1\">1"), "{}", p.html);
        assert!(p.html.ends_with("ch. 1.</p></li></ol></section>"), "{}", p.html);
        assert_eq!(p.html.matches("<h2>References</h2>").count(), 1);
    }

    #[test]
    fn punctuation_stays_with_its_formula() {
        let p = page("Take $x$, then ($y$). End $z$ here.\n");
        assert_eq!(p.html.matches("<span class=\"nb\">").count(), 2, "{}", p.html);
        assert!(p.html.contains("</math></span>,</span> then <span class=\"nb\">(<span"), "{}", p.html);
        assert!(p.html.contains("</math></span>).</span> End"), "{}", p.html);
        assert_eq!(p.pieces[0].text, "Take x, then (y). End z here.");
    }

    #[test]
    fn raw_html_is_shown_not_run() {
        let p = page("<script>alert(1)</script>\n\na <img src=x onerror=y> b<br>c\n");
        assert!(!p.html.contains("<script>") && !p.html.contains("<img"), "{}", p.html);
        assert!(p.html.contains("b<br>c"));
    }

    #[test]
    fn a_program_keeps_its_output() {
        let p = page("```python\nimport x\ndef f():\n    pass\n```\n\n```text\n42\n```\n\n```text\nalone\n```\n");
        assert_eq!(p.html.matches("<div class=\"code\"").count(), 2, "{}", p.html);
        assert!(p.html.contains("<b>Output</b>"));
        let code: Vec<_> = p.pieces.iter().filter(|p| p.kind == Kind::Code).map(|p| p.title.as_str()).collect();
        assert_eq!(code, ["def f()"]);
    }

    #[test]
    fn an_image_under_a_box_title_is_a_figure() {
        let p = page("> [!example] Title\n> ![[plot.svg]]\n> 1. First\n\n> [!tip] Other\n> ![[plot.svg]] and text\n");
        assert!(p.html.contains("<h4>Title</h4><span class=\"missing\">Missing image: plot</span><ol>"), "{}", p.html);
        assert!(p.html.contains("<h4>Other</h4><p><span class=\"missing\">"), "{}", p.html);
    }

    #[test]
    fn reads_the_size_of_a_figure() {
        assert_eq!(svg_size(b"<svg viewBox=\"0 0 760 480\" width=\"380\" height=\"240\">"), Some((380.0, 240.0)));
        assert_eq!(svg_size(b"<?xml?><svg viewBox='0 0 760 480'>"), Some((760.0, 480.0)));
        assert_eq!(svg_size(b"\x89PNG"), None);
    }
}
