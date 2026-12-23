//! Formulas: LaTeX to MathML, and the meaning of the symbols a formula uses.

use pulldown_latex::{Parser, RenderConfig, Storage, config::DisplayMode, mathml::push_mathml};
use serde::Serialize;

use crate::code::escape;

/// MathML for a formula. A formula that cannot be read is shown as its source, never dropped.
pub fn render(tex: &str, display: bool) -> String {
    let storage = Storage::new();
    let mut html = String::new();
    let display_mode = if display { DisplayMode::Block } else { DisplayMode::Inline };
    let config = RenderConfig { display_mode, ..Default::default() };
    if push_mathml(&mut html, Parser::new(tex, &storage), config).is_err() || html.contains("<merror") {
        html.clear();
        html.push_str("<code class=\"tex\">");
        escape(&mut html, tex);
        html.push_str("</code>");
        return html;
    }
    take_spaces_out_of_scripts(&mut html);
    // The renderer escapes its own hard spaces, which would then show as "&nbsp;".
    html = html.replace("&amp;nbsp;", "\u{a0}");
    // The micro sign has no italic form: use the Greek letter.
    html = html.replace("<mi>\u{b5}</mi>", "<mi>\u{3bc}</mi>");
    // The renderer writes accents as plain letters: a bar would not stretch over what it covers.
    for (accent, stretchy) in [("‾", true), ("^", false), ("~", false), ("→", true), ("˙", false), ("¨", false)] {
        let letter = format!("<mi>{accent}</mi></mover>");
        while let Some(at) = html.find(&letter) {
            html.replace_range(at..at + letter.len(), &format!("<mo stretchy=\"{stretchy}\">{accent}</mo></mover>"));
            if let Some(start) = opening_mover(&html[..at]) {
                html.insert_str(start + "<mover".len(), " accent=\"true\"");
            }
        }
    }
    html
}

/// The space before a function name such as `\log` ends up inside its script, which then has one child
/// too many and is not drawn as a script. Moves it in front.
fn take_spaces_out_of_scripts(html: &mut String) {
    const SPACE: &str = "<mspace ";
    let mut from = 0;
    while let Some(start) = html[from..].find(SPACE).map(|i| from + i) {
        let Some(end) = html[start..].find("/>").map(|i| start + i + 2) else { return };
        from = end;
        let mut to = start;
        while let Some(script) = ["<msub>", "<msup>", "<msubsup>", "<munder>", "<mover>", "<munderover>"]
            .iter()
            .find(|s| html[..to].ends_with(*s))
        {
            to -= script.len();
        }
        // `to..start` holds the opening tags, `start..end` the space: swap them.
        let swapped = format!("{}{}", &html[start..end], &html[to..start]);
        html.replace_range(to..end, &swapped);
    }
}

/// Start of the `<mover` that is still open at the end of `html`.
fn opening_mover(html: &str) -> Option<usize> {
    let mut closed = 0;
    let mut end = html.len();
    loop {
        let start = html[..end].rfind("<mover");
        let close = html[..end].rfind("</mover>");
        if close > start {
            closed += 1;
            end = close?;
        } else if closed > 0 {
            closed -= 1;
            end = start?;
        } else {
            return start;
        }
    }
}

/// A symbol, how to say it, and what it asks to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Symbol {
    #[serde(skip)]
    commands: &'static [&'static str],
    pub sign: &'static str,
    pub name: &'static str,
    pub meaning: &'static str,
    /// Chapter that teaches it, when the book has one.
    pub chapter: &'static str,
}

macro_rules! symbols {
    ($([$($command:literal),+] $sign:literal $name:literal $meaning:literal $chapter:literal;)+) => {
        &[$(Symbol { commands: &[$($command),+], sign: $sign, name: $name, meaning: $meaning, chapter: $chapter }),+]
    };
}

const SYMBOLS: &[Symbol] = symbols! {
    ["sum"] "Σ" "sum" "Add up all the terms, one for each value of the letter written below it." "Summation Notation";
    ["prod"] "Π" "product" "Multiply all the terms together, one for each value of the letter written below it." "Summation Notation";
    ["int", "iint", "oint"] "∫" "integral" "Add up infinitely many thin slices: the area under a curve." "Integral";
    ["frac", "dfrac", "tfrac"] "a/b" "fraction" "The top divided by the bottom." "";
    ["binom", "dbinom"] "(n k)" "n choose k" "How many ways there are to pick k things out of n, when order does not matter." "Combinatorics";
    ["sqrt"] "√" "square root" "The number that, multiplied by itself, gives what is under the sign." "";
    ["log", "ln", "lg"] "log" "logarithm" "Which power gives this number? It turns multiplications into additions." "Logarithm";
    ["exp"] "exp" "exponential" "The number e (about 2.718) raised to this power." "Exponential Function";
    ["partial"] "∂" "partial derivative" "How fast a quantity changes when one variable moves and the others stay still." "Partial Derivative";
    ["nabla"] "∇" "gradient" "All the partial derivatives together: the direction of steepest increase." "Gradient";
    ["lim"] "lim" "limit" "The value that is approached, as close as you like." "Limit";
    ["infty"] "∞" "infinity" "Without end." "";
    ["mid"] "|" "given" "What is on the right is already known. P(A | B) is the chance of A when B is true." "Conditional Probability";
    ["sim"] "~" "is distributed as" "The quantity on the left is random and follows the law on the right." "Probability Distribution";
    ["propto"] "∝" "is proportional to" "Both sides grow by the same factor." "";
    ["approx", "simeq"] "≈" "is about" "Close to, but not exactly equal." "";
    ["equiv"] "≡" "is identical to" "Equal by definition, or equal for every value." "";
    ["ne", "neq"] "≠" "is not equal to" "The two sides differ." "";
    ["le", "leq"] "≤" "at most" "Smaller than, or equal to." "";
    ["ge", "geq"] "≥" "at least" "Greater than, or equal to." "";
    ["ll"] "≪" "much smaller than" "So small that it can often be ignored." "";
    ["gg"] "≫" "much greater than" "So large that the other side can often be ignored." "";
    ["in"] "∈" "is in" "The thing on the left belongs to the set on the right." "Set";
    ["notin"] "∉" "is not in" "The thing on the left is outside the set." "Set";
    ["subset", "subseteq"] "⊆" "is contained in" "Every element of the left set is also in the right set." "Set";
    ["cup", "bigcup"] "∪" "union" "In one set, or the other, or both." "Set";
    ["cap", "bigcap"] "∩" "intersection" "In both sets at once." "Set";
    ["emptyset", "varnothing"] "∅" "empty set" "The set with nothing in it." "Set";
    ["forall"] "∀" "for all" "True for every one of them, without exception." "Predicate Logic";
    ["exists"] "∃" "there exists" "At least one of them makes it true." "Predicate Logic";
    ["neg", "lnot"] "¬" "not" "The opposite is true." "Propositional Logic";
    ["land", "wedge"] "∧" "and" "Both are true." "Propositional Logic";
    ["lor", "vee"] "∨" "or" "At least one is true." "Propositional Logic";
    ["Rightarrow", "implies"] "⇒" "implies" "If the left side is true, so is the right side." "Propositional Logic";
    ["iff", "Leftrightarrow"] "⇔" "if and only if" "Both sides are true together, or false together." "Propositional Logic";
    ["to", "rightarrow", "mapsto", "longrightarrow"] "→" "goes to" "From what is on the left to what is on the right." "";
    ["hat", "widehat"] "x̂" "hat" "An estimate: computed from the data, not the true value." "Estimator";
    ["bar", "overline"] "x̄" "bar" "Usually an average." "Descriptive Statistics";
    ["max"] "max" "maximum" "The largest of the listed values." "";
    ["min"] "min" "minimum" "The smallest of the listed values." "";
    ["arg"] "arg max" "argument" "Not the best value itself, but where it is reached." "";
    ["cdot", "times"] "×" "times" "Multiply." "";
    ["pm"] "±" "plus or minus" "Two answers: one with plus, one with minus." "";
    ["Delta"] "Δ" "delta" "A change: the value after, minus the value before." "";
    ["mathbb{R}"] "ℝ" "the real numbers" "Any number on the number line." "Set";
    ["mathbb{N}"] "ℕ" "the natural numbers" "0, 1, 2, 3 and so on." "Set";
    ["mathbb{Z}"] "ℤ" "the integers" "Whole numbers, negative ones included." "Set";
    ["mathbb{E}", "operatorname{E}"] "E" "expected value" "The average over very many repetitions." "Expected Value";
    ["operatorname{Var}"] "Var" "variance" "How spread out the values are around their mean." "Variance";
    ["operatorname{Cov}"] "Cov" "covariance" "Whether two quantities move together." "Covariance";
    ["vec", "boldsymbol"] "x" "vector" "A list of numbers handled as one object, often drawn as an arrow." "Vector";
    ["top"] "ᵀ" "transpose" "The same table with rows and columns swapped." "Matrix";
    ["lVert", "Vert"] "‖x‖" "norm" "The length of a vector." "Vector";
    ["langle"] "⟨x⟩" "angle brackets" "An average, or the inner product when there is a comma inside." "";
    ["bmod", "pmod"] "mod" "modulo" "The remainder of a division: 7 mod 3 = 1." "";
    ["circ"] "∘ or °" "circle" "One function after another, or a degree sign." "";
    ["det"] "det" "determinant" "By how much a matrix stretches areas or volumes." "Determinant";
    ["lfloor"] "⌊x⌋" "floor" "Round down to a whole number." "";
    ["lceil"] "⌈x⌉" "ceiling" "Round up to a whole number." "";
    ["begin{cases}"] "{" "cases" "Several rules: use the line whose condition is true." "";
    ["begin{pmatrix}", "begin{bmatrix}"] "[ ]" "matrix" "A table of numbers handled as one object." "Matrix";
    ["mathbf"] "x" "bold letter" "A whole list of numbers (a vector) or a table (a matrix), not a single one." "Vector";
};

const GREEK: &[(&str, &str)] = &[
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("Gamma", "Γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("varepsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("Theta", "Θ"),
    ("kappa", "κ"),
    ("lambda", "λ"),
    ("Lambda", "Λ"),
    ("mu", "μ"),
    ("nu", "ν"),
    ("xi", "ξ"),
    ("pi", "π"),
    ("rho", "ρ"),
    ("sigma", "σ"),
    ("Sigma", "Σ"),
    ("tau", "τ"),
    ("phi", "φ"),
    ("varphi", "φ"),
    ("Phi", "Φ"),
    ("chi", "χ"),
    ("psi", "ψ"),
    ("omega", "ω"),
    ("Omega", "Ω"),
];

/// Symbols that appear in a formula, in the order they are met.
pub fn symbols(tex: &str) -> Vec<Symbol> {
    let mut found: Vec<Symbol> = vec![];
    for (at, _) in tex.match_indices('\\') {
        let rest = &tex[at + 1..];
        let name = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
        // Commands such as \mathbb{R} only mean something with their argument.
        let argument = rest[name..].strip_prefix('{').and_then(|r| r.find('}')).map(|end| &rest[..name + end + 2]);
        let known = SYMBOLS.iter().find(|s| s.commands.iter().any(|c| *c == &rest[..name] || Some(*c) == argument));
        let symbol = known.copied().or_else(|| greek(&rest[..name]));
        found.extend(symbol.filter(|s| !found.contains(s)));
    }
    if tex.contains('!') {
        found.push(Symbol {
            commands: &[],
            sign: "n!",
            name: "factorial",
            meaning: "Multiply all the whole numbers from 1 to n: 4! = 4 × 3 × 2 × 1 = 24.",
            chapter: "Combinatorics",
        });
    }
    found
}

/// A formula on one line of plain text, for search results: `\frac{a}{2} \le \mu` gives `a/2 ≤ μ`.
pub fn readable(tex: &str) -> String {
    let mut text = String::with_capacity(tex.len());
    let mut rest = tex;
    let mut fractions = 0;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' => {
                let name = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
                if name == 0 {
                    // Spacing (`\,`) and escaped signs (`\%`).
                    if let Some(sign) = rest.chars().next() {
                        text.push(if matches!(sign, '%' | '{' | '}' | '$' | '#' | '&' | '_') { sign } else { ' ' });
                        rest = &rest[sign.len_utf8()..];
                    }
                    continue;
                }
                let command = &rest[..name];
                rest = &rest[name..];
                match command {
                    "frac" | "dfrac" | "tfrac" => fractions += 1,
                    "begin" | "end" => rest = rest.split_once('}').map_or("", |(_, r)| r),
                    "log" | "ln" | "exp" | "max" | "min" | "lim" | "det" | "sin" | "cos" | "tan" | "arg" => {
                        text.push_str(command);
                    }
                    "dots" | "ldots" | "cdots" => text.push('…'),
                    "quad" | "qquad" => text.push(' '),
                    "cdot" => text.push('·'),
                    _ => {
                        // Signs made of several characters, such as `x̂`, are examples rather than signs.
                        let symbol =
                            SYMBOLS.iter().find(|s| s.commands.contains(&command)).copied().or_else(|| greek(command));
                        text.push_str(
                            symbol.map(|s| s.sign).filter(|s| s.chars().count() == 1 && *s != "x").unwrap_or_default(),
                        );
                    }
                }
            }
            '}' if fractions > 0 && rest.starts_with('{') => {
                fractions -= 1;
                text.push('/');
            }
            '^' if rest.starts_with(['2', '3']) => {
                text.push(if rest.starts_with('2') { '²' } else { '³' });
                rest = &rest[1..];
            }
            '{' | '}' | '&' => {}
            _ => text.push(c),
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn greek(command: &str) -> Option<Symbol> {
    let (name, sign) = GREEK.iter().find(|(name, _)| *name == command)?;
    let name = name.strip_prefix("var").unwrap_or(name);
    Some(Symbol {
        commands: &[],
        sign,
        name,
        meaning: "A Greek letter used as a name, like x. The text says what it stands for.",
        chapter: "",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_stretches_and_a_hat_does_not() {
        assert!(render(r"\overline{2pq}", false).contains("<mo stretchy=\"true\">‾</mo></mover>"));
        let hat = "<mover accent=\"true\"><mi>p</mi><mo stretchy=\"false\">^</mo></mover>";
        assert!(render(r"\hat p", false).contains(hat));
        assert!(render(r"-\log_{10} p", false).contains("/><msub><mi>log</mi><mrow><mn>10</mn></mrow></msub>"));
        assert!(render(r"x \sin_a^2 y", false).contains("/><msubsup><mi>sin</mi>"));
        assert!(render(r"\mu", false).contains("<mi>\u{3bc}</mi>"));
        assert!(render(r"1\ \mu\mathrm{m}^3", false).contains("<mn>1</mn><mtext>\u{a0}</mtext>"));
        let nested = render(r"\overline{\hat p + \hat q}", false);
        assert!(nested.contains(hat), "{nested}");
        assert_eq!(nested.matches("<mover accent=\"true\">").count(), 3, "{nested}");
    }

    #[test]
    fn an_unreadable_formula_shows_its_source() {
        assert_eq!(render(r"\nope <", true), "<code class=\"tex\">\\nope &lt;</code>");
    }

    #[test]
    fn formulas_become_plain_text() {
        assert_eq!(readable(r"\frac{a}{2} \le \mu \times \log x"), "a/2 ≤ μ × log x");
        assert_eq!(readable(r"P(A \mid B),\ 5\,\% \text{ of } \hat p"), "P(A | B), 5 % of p");
        assert_eq!(readable(r"\begin{cases} 1 & x \ge 0 \end{cases}"), "1 x ≥ 0");
        assert_eq!(readable("p^2 + 2pq^n"), "p² + 2pq^n");
    }

    #[test]
    fn explains_each_symbol_once() {
        let names = |tex| symbols(tex).iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names(r"X^2 = \sum_i \frac{(O-E)^2}{E} + \sum_j 1"), ["sum", "fraction"]);
        assert_eq!(names(r"x \in \mathbb{R}, \mathbb{Q}, n!"), ["is in", "the real numbers", "factorial"]);
        assert_eq!(names(r"\leftarrow \infty"), ["infinity"], "\\le and \\in are not read inside longer names");
        assert_eq!(names(r"\varepsilon \mu"), ["epsilon", "mu"]);
        assert!(names("p + q").is_empty());
    }
}
