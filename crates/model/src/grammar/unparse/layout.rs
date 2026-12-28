//! Laying out the tokens of a printing (step 54d): by the grammar's layout
//! marks, or plainly for targets whose grammar has none.

use super::Token;
use crate::grammars::LayoutKind;

/// Tokens joined by the grammar's layout marks alone: one space between
/// words on a line unless `? glue ?` is between them; `? newline ?` ends
/// the line (two make an empty one); `? indent ?` and `? dedent ?` move the
/// indentation of the lines after by `step` spaces (the grammar's
/// `? indentation N ?`, two by default); `? flush ?` starts the next line
/// at the left margin; what follows `? align ?` starts at one column in
/// lines that follow one another. A group (`? group N ?` … `? end ?`) is written on
/// one line when it fits its width `N` and what follows it on its line
/// fits `max` (`? width N ?`, 100 by default), else broken at its
/// `? line ?` marks; of the layouts of an alternative that must fit
/// (`? fits ?`), the first whose lines fit is written, else the last. No
/// line ends in a space.
pub fn marked(tokens: &[Token], step: usize, max: usize) -> String {
    let mut st = Layout {
        out: String::new(),
        indent: 0,
        line_start: true,
        glue: false,
        flush: false,
        broken: false,
        past: false,
    };
    st.render(tokens, false, step, max, 0);
    if st.out.contains(ALIGN) {
        aligned(&st.out)
    } else {
        st.out
    }
}

/// Where a line is to be aligned (`? align ?`), until every line is
/// written: no text of a model holds this character.
const ALIGN: char = '\u{1}';

/// The text with spaces for each [`ALIGN`], so that what follows it starts
/// at one column in lines that follow one another (the notes of a
/// structure's fields, as rustfmt and gofmt write them).
fn aligned(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let before = |l: &str| l.split_once(ALIGN).map(|(a, _)| a.chars().count());
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut at = 0;
    while at < lines.len() {
        let run = lines[at..].iter().take_while(|l| l.contains(ALIGN)).count();
        let widest = lines[at..at + run].iter().filter_map(|l| before(l)).max();
        for l in &lines[at..at + run] {
            let (a, b) = l.split_once(ALIGN).expect("counted above");
            let pad = widest.unwrap_or(0) - a.chars().count();
            out.push(format!("{a}{}{}", " ".repeat(pad), b.replace(ALIGN, "")));
        }
        out.extend(lines.get(at + run).map(|l| (*l).to_string()));
        at += run + 1;
    }
    out.join("\n")
}

/// The state of [`marked`] as it writes.
struct Layout {
    out: String,
    indent: usize,
    line_start: bool,
    glue: bool,
    flush: bool,
    /// Whether a group was broken: an alternative that must fit then does
    /// not.
    broken: bool,
    /// Whether what is tried on one line passed its end: nothing more of it
    /// matters.
    past: bool,
}

impl Layout {
    /// A copy to try something on: only the current line of the output is
    /// copied, with the offset it starts at in this one.
    fn trial(&self) -> (Layout, usize) {
        let cut = self.out.rfind('\n').map_or(0, |i| i + 1);
        let one = Layout {
            out: self.out[cut..].to_string(),
            indent: self.indent,
            line_start: self.line_start,
            glue: self.glue,
            flush: self.flush,
            broken: self.broken,
            past: self.past,
        };
        (one, cut)
    }

    /// Takes what was tried on a copy made at `cut`.
    fn adopt(&mut self, one: Layout, cut: usize) {
        self.out.truncate(cut);
        self.out += &one.out;
        self.indent = one.indent;
        self.line_start = one.line_start;
        self.glue = one.glue;
        self.flush = one.flush;
        self.broken = one.broken;
        self.past = one.past;
    }

    /// The column the next character is written at.
    fn column(&self) -> usize {
        let line = self.out.rsplit('\n').next().unwrap_or_default();
        line.chars().count()
    }

    /// Whether every line written since `from` (a byte offset) fits `max`.
    fn fits_since(&self, from: usize, max: usize) -> bool {
        let start = self.out[..from].rfind('\n').map_or(0, |i| i + 1);
        self.out[start..]
            .split('\n')
            .all(|l| l.chars().count() <= max)
    }

    fn word(&mut self, t: &Token, step: usize, max: usize) {
        let margin = " ".repeat(self.indent * step);
        let fitted = t.fitted.map(|f| f.lines(&t.text, margin.len(), max));
        let text = fitted.as_deref().unwrap_or(&t.text);
        if self.line_start && self.flush {
            self.flush = false;
        } else if self.line_start {
            self.out += &margin;
        } else if !self.glue {
            self.out.push(' ');
        }
        // The lines of a word after its first take the margin, empty lines
        // none.
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                self.out.push('\n');
                if !line.is_empty() {
                    self.out += &margin;
                }
            }
            self.out += line;
        }
        self.line_start = false;
        self.glue = false;
    }

    fn newline(&mut self) {
        self.out.push('\n');
        self.line_start = true;
    }

    /// Writes `tokens`; in a group tried on one line, `flat`, which ends
    /// where that line does. `tail` is the width of what follows them on
    /// their last line.
    fn render(&mut self, tokens: &[Token], flat: bool, step: usize, max: usize, tail: usize) {
        let mut i = 0;
        while i < tokens.len() && !self.past {
            let t = &tokens[i];
            if let Some(choices) = &t.choices {
                self.choose(choices, &tokens[i + 1..], flat, step, max, tail);
                i += 1;
                continue;
            }
            match &t.mark {
                Some(LayoutKind::Newline) => {
                    self.newline();
                    self.past = flat;
                }
                Some(LayoutKind::Indent) => self.indent += 1,
                Some(LayoutKind::Dedent) => self.indent = self.indent.saturating_sub(1),
                Some(LayoutKind::Glue) => self.glue = true,
                Some(LayoutKind::Flush) => self.flush = true,
                Some(LayoutKind::Align) => self.out.push(ALIGN),
                Some(LayoutKind::Line) => {
                    if !flat {
                        self.newline();
                    }
                }
                Some(LayoutKind::Fits | LayoutKind::End) => {}
                Some(LayoutKind::Group) => {
                    let end = group_end(tokens, i);
                    let inner = &tokens[i + 1..end];
                    let (mut one, cut) = self.trial();
                    let before = one.column();
                    let after = rest(&tokens[end + 1..], one.glue, tail);
                    one.render(inner, true, step, max, after);
                    let width = one.column().saturating_sub(before);
                    let fits = !one.past
                        && !one.out.contains('\n')
                        && t.width.is_none_or(|w| width <= w)
                        && one.column() + rest(&tokens[end + 1..], one.glue, tail) <= max;
                    if flat || fits {
                        self.adopt(one, cut);
                    } else {
                        self.render(inner, false, step, max, after);
                        self.broken = true;
                    }
                    i = end;
                }
                None => {
                    self.word(t, step, max);
                    // Bytes are no fewer than columns, and faster to count.
                    self.past = flat && self.out.len() > max && self.column() > max;
                }
            }
            i += 1;
        }
    }

    /// Writes the first of `choices` whose lines fit `max`, with what
    /// follows it on its line, and whose groups are all on one line; else
    /// the last.
    fn choose(
        &mut self,
        choices: &[Vec<Token>],
        after: &[Token],
        flat: bool,
        step: usize,
        max: usize,
        tail: usize,
    ) {
        let broken = self.broken;
        for (k, c) in choices.iter().enumerate() {
            let (mut one, cut) = self.trial();
            let from = one.out.len();
            one.broken = false;
            one.render(c, flat, step, max, rest(after, false, tail));
            let last = k + 1 == choices.len();
            if last
                || one.past
                || (!one.broken
                    && one.fits_since(from, max)
                    // What ended its line has nothing after it there.
                    && (one.line_start || one.column() + rest(after, one.glue, tail) <= max))
            {
                one.broken |= broken;
                self.adopt(one, cut);
                return;
            }
        }
    }
}

/// The index of the `? end ?` of the group that starts at `at`.
fn group_end(tokens: &[Token], at: usize) -> usize {
    let mut depth = 0;
    for (i, t) in tokens.iter().enumerate().skip(at) {
        match t.mark {
            Some(LayoutKind::Group) => depth += 1,
            Some(LayoutKind::End) => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    tokens.len().saturating_sub(1)
}

/// The width of what follows on its line, up to the first place it may
/// end: a new line or a `? line ?`; groups and choices measured on one
/// line (their first layout). `tail` when nothing of `tokens` ends the line.
fn rest(tokens: &[Token], glued: bool, tail: usize) -> usize {
    let (width, ended) = width_of(tokens, glued);
    if ended { width } else { width + tail }
}

/// The width of [`rest`], and whether the line may end in `tokens`.
fn width_of(tokens: &[Token], glued: bool) -> (usize, bool) {
    let mut width = 0;
    let mut glue = glued;
    for t in tokens {
        if let Some(c) = t.choices.as_deref().and_then(<[_]>::first) {
            let (inner, ended) = width_of(c, glue);
            width += inner;
            if ended {
                return (width, true);
            }
            glue = false;
            continue;
        }
        match t.mark {
            Some(LayoutKind::Newline | LayoutKind::Line) => return (width, true),
            Some(LayoutKind::Glue) => glue = true,
            Some(_) => {}
            None => {
                if !glue {
                    width += 1;
                }
                width += t
                    .text
                    .split('\n')
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .count();
                if t.text.contains('\n') {
                    return (width, true);
                }
                glue = false;
            }
        }
    }
    (width, false)
}

/// Tokens joined into text: a line after `{`, `;`, `}` and a documentation
/// comment, the lines of a block indented by two spaces; no space before
/// `,`, `;`, `)`, `]`, `.`, `->`, `::`, `..`, nor after `(`, `[`, `.`, `->`,
/// `::`, `..`, `!`; none before `(` or `[` after a value (a call, a type).
pub fn layout(tokens: &[Token]) -> String {
    let mut out = String::new();
    let mut indent = 0usize;
    let mut line_start = true;
    let mut prev: Option<&Token> = None;
    // Whether `prev` is a `-` that negates (`= -18`), not one that
    // subtracts (`a - b`): it follows no value.
    let mut negates = false;
    // Whether each open brace holds a sequence's elements (`Integer[]{1,
    // 2}`, after `]`), written on its line, rather than a block.
    let mut braces: Vec<bool> = Vec::new();
    // The token before `prev`, and the one before that: `->select x (`.
    let mut before: [Option<&Token>; 2] = [None, None];
    for t in tokens {
        let s = t.text.as_str();
        let inline = match s {
            "{" => prev.is_some_and(|p| p.text == "]"),
            "}" => braces.pop().unwrap_or(false),
            _ => false,
        };
        if s == "}" && !inline {
            indent = indent.saturating_sub(1);
            if !line_start {
                out.push('\n');
                line_start = true;
            }
        }
        if line_start {
            // A word that continues a block's statement (`} else {`).
            let continues = matches!(s, "else" | "do" | "or") && out.ends_with("}\n");
            if continues {
                out.pop();
                out.push(' ');
            } else {
                out += &"  ".repeat(indent);
            }
        } else {
            let p = prev.map_or("", |p| p.text.as_str());
            // The variable of a sequence expansion is not called:
            // `->select x (…)`.
            let expansion = s == "("
                && before[1].is_some_and(|o| o.keyword)
                && before[0].is_some_and(|a| a.text == "->");
            let no_space_before = matches!(s, "," | ";" | ")" | "]" | "." | "->" | "::" | "..")
                // A call or a multiplicity, also written as one word
                // (`Integer[0..1]`).
                || ((matches!(s, "(" | "[") || s.starts_with('['))
                    && prev.is_some_and(|p| !p.keyword || p.text == "]")
                    && !expansion)
                || (inline && (s == "}" || p == "]"))
                || matches!(p, "(" | "[" | "." | "->" | "::" | ".." | "!")
                || (p == "{" && braces.last() == Some(&true))
                || negates;
            if !no_space_before {
                out.push(' ');
            }
        }
        // A word of several lines (a documentation comment) keeps the
        // indentation of its first.
        out += &s.replace('\n', &format!("\n{}", "  ".repeat(indent)));
        line_start = false;
        let breaks =
            (matches!(s, "{" | ";" | "}") && !inline) || (!t.keyword && s.starts_with("/**"));
        if s == "{" {
            braces.push(inline);
            if !inline {
                indent += 1;
            }
        }
        if breaks {
            out.push('\n');
            line_start = true;
        }
        negates = s == "-"
            && t.keyword
            && prev.is_none_or(|p| p.keyword && !matches!(p.text.as_str(), ")" | "]" | "this"));
        before = [before[1], prev];
        prev = Some(t);
    }
    if !line_start {
        out.push('\n');
    }
    out
}
