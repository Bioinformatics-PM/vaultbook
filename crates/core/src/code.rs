//! Syntax highlighting. Colours belong to the stylesheet: the HTML only carries short class names.

use std::sync::LazyLock;

use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);

/// Highlighted lines, each in its own `<span class="l">` so that a wrapped line can be indented.
pub fn highlight(code: &str, language: &str) -> String {
    let syntax = find(language);
    let mut state = syntax.map(ParseState::new);
    let mut stack = ScopeStack::new();
    let mut html = String::with_capacity(code.len() * 2);
    for line in code.split_inclusive('\n') {
        html.push_str("<span class=\"l\">");
        let ops = state.as_mut().and_then(|s| s.parse_line(line, &SYNTAXES).ok()).unwrap_or_default();
        let mut from = 0;
        for (at, op) in ops {
            token(&mut html, &line[from..at], &stack);
            from = at;
            if stack.apply(&op).is_err() {
                stack = ScopeStack::new();
            }
        }
        token(&mut html, &line[from..], &stack);
        html.push_str("</span>");
    }
    html
}

fn find(language: &str) -> Option<&'static SyntaxReference> {
    let name = match language {
        "" | "text" | "console" => return None,
        "snakemake" => "python",
        other => other,
    };
    SYNTAXES.find_syntax_by_token(name)
}

fn token(html: &mut String, text: &str, stack: &ScopeStack) {
    if text.is_empty() {
        return;
    }
    match class(stack).filter(|_| !text.trim().is_empty()) {
        Some(class) => {
            html.push_str("<i class=\"");
            html.push_str(class);
            html.push_str("\">");
            escape(html, text);
            html.push_str("</i>");
        }
        None => escape(html, text),
    }
}

/// `c`omment, `s`tring, `n`umber, `k`eyword, `f`unction or `t`ype, from the innermost scope that says so.
fn class(stack: &ScopeStack) -> Option<&'static str> {
    stack.scopes.iter().rev().find_map(|scope| {
        let name = scope.build_string();
        let is = |prefix: &str| name.starts_with(prefix);
        if is("comment") {
            Some("c")
        } else if is("string") {
            Some("s")
        } else if is("constant") {
            Some("n")
        } else if (is("keyword") && !is("keyword.operator")) || is("storage") || is("keyword.operator.logical") {
            Some("k")
        } else if is("entity.name.function") || is("support.function") {
            Some("f")
        } else if is("entity.name.class") || is("entity.name.type") || is("support.type") {
            Some("t")
        } else {
            None
        }
    })
}

pub fn escape(html: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            _ => html.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_python_and_keeps_every_character() {
        let html = highlight("def f(x):  # <note>\n    return \"a\" + 1\n", "python");
        assert!(html.contains("<i class=\"k\">def</i>"), "{html}");
        assert!(html.contains("<i class=\"f\">f</i>"), "{html}");
        assert!(html.contains("&lt;note&gt;"), "{html}");
        assert!(html.contains("<i class=\"n\">1</i>"), "{html}");
        assert_eq!(html.matches("<span class=\"l\">").count(), 2);
    }

    #[test]
    fn unknown_languages_are_plain_text() {
        assert_eq!(highlight("a < b", "nope"), "<span class=\"l\">a &lt; b</span>");
    }
}
