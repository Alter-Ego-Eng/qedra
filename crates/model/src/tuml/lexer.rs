//! Tokenizer for `.tuml`. Pure function of the input text.
//!
//! Markdown presentation is layout, like spaces: heading markers (`#` at the
//! start of a line), `*` bullets (the same as `-`), and emphasis or code
//! markers (`*`, `**`, `***`, `_`, `__`, `` ` ``) around words. They never
//! reach the parser, so they cannot become part of a name, and positions still
//! refer to the original text. Strictness: markers inside a word, unbalanced
//! markers and stray markers are errors, never guesses. Text in quotes is
//! taken literally. `qed fmt` prints the canonical form, without markup.
//!
//! Descriptions are the exception: consecutive lines that start with `>` form
//! one `Description` token whose text is kept verbatim (Markdown included).

use super::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tok {
    Word(String),
    Number(String),
    Str(String),
    Colon,
    Comma,
    Period,
    LParen,
    RParen,
    Dash,
    /// An operator or bracket of a formula (step 57), in its canonical
    /// spelling: `+`, `−`, `·`, `/`, `^`, `√`, `|`, `⌊`, `⌋`, `⌈`, `⌉`.
    /// `×` and `⋅` are read as `·`.
    Op(&'static str),
    /// An exponent written in superscript (`²`, `⁻¹`), as ASCII digits with
    /// an optional `-`.
    Super(String),
    /// A function of a formula with its opening parenthesis, written
    /// together (`min(`, `sqrt(`): the name of the function.
    Call(&'static str),
    /// A description: consecutive lines starting with `>`, without the `>`
    /// and one following space. Raw Markdown, never interpreted.
    Description(String),
    Eof,
}

/// 1-based source position, in the model or in a patch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Pos {
    pub line: u32,
    pub column: u32,
    /// True for positions in a patch, false for positions in the model.
    pub patch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub tok: Tok,
    pub pos: Pos,
}

pub fn tokenize(text: &str) -> Result<Vec<Token>, Error> {
    tokenize_in(text, false)
}

/// Tokenize, marking positions as patch positions when `patch` is true. A
/// sentence that nests too deep for a stack is refused.
pub fn tokenize_in(text: &str, patch: bool) -> Result<Vec<Token>, Error> {
    tokenize_unmeasured(text, patch).and_then(super::nesting::within)
}

/// The same, however deep a sentence nests.
pub(super) fn tokenize_unmeasured(text: &str, patch: bool) -> Result<Vec<Token>, Error> {
    tokenize_written(text, patch).map(accept_variants)
}

/// A word or a number, its characters ASCII: the text is as long as they
/// are many, so it is allocated once.
fn written(chars: &[char]) -> String {
    let mut s = String::with_capacity(chars.len());
    s.extend(chars);
    s
}

/// The tokens as written: accepted phrases not yet replaced.
pub fn tokenize_written(text: &str, patch: bool) -> Result<Vec<Token>, Error> {
    let chars: Vec<char> = text.chars().collect();
    // Texts have about six characters a word: a list that grows less often.
    let mut out = Vec::with_capacity(text.len() / 6);
    let (mut i, mut line, mut col) = (0usize, 1u32, 1u32);
    // Open emphasis/code markers on the current line, with their positions.
    let mut open: Vec<(String, Pos)> = Vec::new();
    // Only spaces so far on this line.
    let mut line_start = true;
    while i < chars.len() {
        let c = chars[i];
        let pos = Pos {
            line,
            column: col,
            patch,
        };
        let start = i;
        if c == '\n' {
            if let Some((m, at)) = open.first() {
                return Err(Error::at(
                    *at,
                    format!("\"{m}\" is not closed on this line"),
                ));
            }
        } else if line_start && c == '>' {
            let (text, consumed, lines) = description(&chars, i);
            if text.is_empty() {
                return Err(Error::at(pos, "a description needs text after \">\""));
            }
            out.push(Token {
                tok: Tok::Description(text),
                pos,
            });
            i += consumed;
            line += lines;
            // `i` is now at the end of the last description line.
            col = 1 + chars[..i]
                .iter()
                .rev()
                .take_while(|&&ch| ch != '\n')
                .count() as u32;
            line_start = false;
            continue;
        } else if !c.is_whitespace() {
            if let Some(skip) = markup(&chars, i, line_start, &mut open, pos)? {
                if skip.bullet {
                    out.push(Token {
                        tok: Tok::Dash,
                        pos,
                    });
                }
                i += skip.len;
                col += skip.len as u32;
                line_start = false;
                continue;
            }
            line_start = false;
        }
        let tok = match c {
            '\n' => {
                i += 1;
                line += 1;
                col = 1;
                line_start = true;
                continue;
            }
            c if c.is_whitespace() => {
                i += 1;
                col += 1;
                continue;
            }
            ':' => {
                i += 1;
                Tok::Colon
            }
            ',' => {
                i += 1;
                Tok::Comma
            }
            '.' => {
                i += 1;
                Tok::Period
            }
            '(' => {
                i += 1;
                Tok::LParen
            }
            ')' => {
                i += 1;
                Tok::RParen
            }
            '-' => {
                i += 1;
                Tok::Dash
            }
            c if formula_op(c).is_some() => {
                i += 1;
                Tok::Op(formula_op(c).expect("checked"))
            }
            c if superscript(c).is_some() => {
                let mut digits = String::new();
                while let Some(d) = chars.get(i).and_then(|c| superscript(*c)) {
                    digits.push(d);
                    i += 1;
                }
                Tok::Super(digits)
            }
            c if c.is_ascii_alphabetic() => {
                while i < chars.len() && chars[i].is_ascii_alphanumeric() {
                    i += 1;
                }
                let word = written(&chars[start..i]);
                match FUNCTIONS.iter().find(|f| **f == word) {
                    Some(f) if chars.get(i) == Some(&'(') => {
                        i += 1;
                        Tok::Call(f)
                    }
                    _ => Tok::Word(word),
                }
            }
            c if c.is_ascii_digit() => {
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                // A "." belongs to the number only when a digit follows it.
                if i + 1 < chars.len() && chars[i] == '.' && chars[i + 1].is_ascii_digit() {
                    i += 1;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                Tok::Number(written(&chars[start..i]))
            }
            '"' => {
                i += 1;
                let mut s = String::new();
                loop {
                    match chars.get(i) {
                        None | Some('\n') => {
                            return Err(Error::at(pos, "unterminated text in quotes"));
                        }
                        Some('"') => {
                            i += 1;
                            break;
                        }
                        Some('\\') => match chars.get(i + 1) {
                            Some(e @ ('"' | '\\')) => {
                                s.push(*e);
                                i += 2;
                            }
                            _ => {
                                return Err(Error::at(
                                    pos,
                                    "only \\\" and \\\\ may follow a backslash",
                                ));
                            }
                        },
                        Some(ch) => {
                            s.push(*ch);
                            i += 1;
                        }
                    }
                }
                Tok::Str(s)
            }
            other => return Err(Error::at(pos, format!("unexpected character '{other}'"))),
        };
        col += (i - start) as u32;
        out.push(Token { tok, pos });
    }
    if let Some((m, at)) = open.first() {
        return Err(Error::at(
            *at,
            format!("\"{m}\" is not closed on this line"),
        ));
    }
    out.push(Token {
        tok: Tok::Eof,
        pos: Pos {
            line,
            column: col,
            patch,
        },
    });
    Ok(out)
}

/// The functions of a formula written by name, before their `(`.
pub const FUNCTIONS: &[&str] = &[
    "sqrt", "abs", "min", "max", "exp", "ln", "sin", "cos", "tan", "floor", "ceil",
];

/// The operator a character of a formula stands for, in canonical spelling.
fn formula_op(c: char) -> Option<&'static str> {
    Some(match c {
        '+' => "+",
        '\u{2212}' => "−",
        '\u{b7}' | '\u{d7}' | '\u{22c5}' => "·",
        '/' => "/",
        '^' => "^",
        '\u{221a}' => "√",
        '|' => "|",
        '\u{230a}' => "⌊",
        '\u{230b}' => "⌋",
        '\u{2308}' => "⌈",
        '\u{2309}' => "⌉",
        _ => return None,
    })
}

/// The ASCII digit (or `-`) a superscript character stands for.
fn superscript(c: char) -> Option<char> {
    Some(match c {
        '\u{2070}' => '0',
        '\u{b9}' => '1',
        '\u{b2}' => '2',
        '\u{b3}' => '3',
        '\u{2074}' => '4',
        '\u{2075}' => '5',
        '\u{2076}' => '6',
        '\u{2077}' => '7',
        '\u{2078}' => '8',
        '\u{2079}' => '9',
        '\u{207b}' => '-',
        _ => return None,
    })
}

/// Markdown markup found at `chars[i]`: how many characters to skip, and
/// whether it is a list bullet (which stands for `-`).
struct Markup {
    len: usize,
    bullet: bool,
}

fn is_marker(c: char) -> bool {
    matches!(c, '*' | '_' | '`')
}

fn markup(
    chars: &[char],
    i: usize,
    line_start: bool,
    open: &mut Vec<(String, Pos)>,
    pos: Pos,
) -> Result<Option<Markup>, Error> {
    let c = chars[i];
    let at = |k: usize| chars.get(k).copied();
    let space_after = |k: usize| at(k).is_none_or(char::is_whitespace);
    if line_start && c == '#' {
        let mut n = i;
        while at(n) == Some('#') {
            n += 1;
        }
        if n - i <= 6 && space_after(n) {
            return Ok(Some(Markup {
                len: n - i,
                bullet: false,
            }));
        }
        return Err(Error::at(
            pos,
            "a heading is 1 to 6 \"#\" followed by a space",
        ));
    }
    if line_start && c == '*' && at(i + 1).is_some_and(|n| n == ' ' || n == '\t') {
        return Ok(Some(Markup {
            len: 1,
            bullet: true,
        }));
    }
    if !is_marker(c) {
        return Ok(None);
    }
    let mut n = i;
    while at(n) == Some(c) {
        n += 1;
    }
    let run: String = chars[i..n].iter().collect();
    if !matches!(run.as_str(), "*" | "**" | "***" | "_" | "__" | "`") {
        return Err(Error::at(
            pos,
            format!("\"{run}\" is not emphasis (use *, **, ***, _, __ or `)"),
        ));
    }
    let before = if i == 0 { None } else { at(i - 1) };
    let after = at(n);
    let word = |ch: Option<char>| ch.is_some_and(|ch| ch.is_ascii_alphanumeric());
    let blank = |ch: Option<char>| ch.is_none_or(char::is_whitespace);
    if word(before) && word(after) {
        return Err(Error::at(
            pos,
            format!(
                "\"{run}\" inside a word: names are lowercase words separated by spaces, and emphasis goes around whole words"
            ),
        ));
    }
    let can_close = !blank(before) && !word(after);
    let can_open = !blank(after) && !word(before);
    if can_close && open.last().is_some_and(|(m, _)| *m == run) {
        open.pop();
    } else if can_open {
        open.push((run.clone(), pos));
    } else if can_close {
        let message = match open.last() {
            Some((m, _)) => format!("\"{run}\" closes nothing here: \"{m}\" is open"),
            None => format!("\"{run}\" closes nothing: it was never opened"),
        };
        return Err(Error::at(pos, message));
    } else {
        return Err(Error::at(
            pos,
            format!("\"{run}\" must be next to the words it emphasises"),
        ));
    }
    Ok(Some(Markup {
        len: n - i,
        bullet: false,
    }))
}

/// Read the description starting at `chars[i] == '>'`: the text, the number of
/// characters consumed (up to the end of its last line, excluding the line
/// break), and the number of line breaks crossed.
fn description(chars: &[char], i: usize) -> (String, usize, u32) {
    let mut lines: Vec<String> = Vec::new();
    let mut k = i;
    let mut breaks = 0;
    loop {
        // chars[k] == '>'
        k += 1;
        if chars.get(k) == Some(&' ') {
            k += 1;
        }
        let start = k;
        while k < chars.len() && chars[k] != '\n' {
            k += 1;
        }
        let line: String = chars[start..k].iter().collect();
        lines.push(line.trim_end().to_string());
        // Continue if the next line starts (after spaces) with '>'.
        let mut j = k + 1;
        while j < chars.len() && (chars[j] == ' ' || chars[j] == '\t') {
            j += 1;
        }
        if k < chars.len() && chars.get(j) == Some(&'>') {
            k = j;
            breaks += 1;
        } else {
            break;
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let first = lines
        .iter()
        .position(|l| !l.is_empty())
        .unwrap_or(lines.len());
    (lines[first..].join("\n"), k - i, breaks)
}

/// An accepted phrase (`crate::tuml::fix::TOLERATED`, step 29c) found in
/// a token stream: where it starts, as written, and its canonical phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub pos: Pos,
    pub written: &'static str,
    pub canonical: &'static str,
}

/// The accepted phrases, by their first word, longest first: made once,
/// looked up at each token.
type Phrase = (Vec<&'static str>, &'static str, &'static str);
static PHRASES: std::sync::LazyLock<std::collections::HashMap<&'static str, Vec<Phrase>>> =
    std::sync::LazyLock::new(|| {
        let mut by_first: std::collections::HashMap<&'static str, Vec<Phrase>> =
            std::collections::HashMap::new();
        for (w, c, accepted) in crate::tuml::fix::TOLERATED {
            if *accepted {
                let words: Vec<&'static str> = w.split(' ').collect();
                by_first.entry(words[0]).or_default().push((words, *w, *c));
            }
        }
        for phrases in by_first.values_mut() {
            // Stable: phrases of one length keep the order of the table.
            phrases.sort_by_key(|(words, _, _)| std::cmp::Reverse(words.len()));
        }
        by_first
    });

/// The accepted phrases of a token stream, longest first at each place;
/// quoted text and descriptions are tokens of their own and never match.
pub fn variants(tokens: &[Token]) -> Vec<(usize, usize, Variant)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let found = match &tokens[i].tok {
            Tok::Word(first) => PHRASES.get(first.as_str()).and_then(|phrases| {
                phrases.iter().find(|(words, _, _)| {
                    words.len() <= tokens.len() - i
                        && words
                            .iter()
                            .zip(&tokens[i..])
                            .all(|(w, t)| matches!(&t.tok, Tok::Word(x) if x == w))
                })
            }),
            _ => None,
        };
        if let Some((words, written, canonical)) = found {
            out.push((
                i,
                words.len(),
                Variant {
                    pos: tokens[i].pos,
                    written,
                    canonical,
                },
            ));
            i += words.len();
        } else {
            i += 1;
        }
    }
    out
}

/// The tokens with each accepted phrase replaced by the words of its
/// canonical phrase, at the position of the phrase.
pub(crate) fn accept_variants(tokens: Vec<Token>) -> Vec<Token> {
    let found = variants(&tokens);
    if found.is_empty() {
        return tokens;
    }
    let mut out = Vec::with_capacity(tokens.len());
    let mut next = 0;
    for (start, len, v) in found {
        out.extend_from_slice(&tokens[next..start]);
        out.extend(v.canonical.split(' ').map(|w| Token {
            tok: Tok::Word(w.to_string()),
            pos: v.pos,
        }));
        next = start + len;
    }
    out.extend_from_slice(&tokens[next..]);
    out
}
