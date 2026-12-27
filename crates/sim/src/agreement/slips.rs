//! Slips of a printer (roadmap step 62c): small faults made in the text of
//! the generated code, after everything the model, the transformations and
//! the printing grammars decide. A proof of one target alone reads
//! contracts that the same printer wrote, so a slip made in both says
//! nothing to it; the agreement with the meaning ([`super`]) reads only the
//! code.
//!
//! [`slips`] makes each at one place, everywhere it can be made.
//! [`habits`] are the same mistakes made as a wrong printer would make
//! them: everywhere, in the code and in its contracts alike.

/// A language of generated code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    C,
    SystemVerilog,
}

/// A faulty text of one file.
#[derive(Debug, Clone)]
pub struct Slip {
    /// What kind of mistake it is.
    pub kind: &'static str,
    /// The line, counted from 1; 0 when made everywhere.
    pub line: usize,
    /// What was written, and what it became.
    pub what: String,
    pub text: String,
}

/// Every kind of slip, in the order of the tables.
pub const KINDS: [&str; 10] = [
    "narrower cast",
    "sign lost",
    "operator mistaken",
    "operands swapped",
    "number off by one",
    "line left out",
    "branch never taken",
    "another constant",
    "two values with one code",
    "narrower storage",
];

/// A text replaced by another within a line.
type Swap = (&'static str, &'static str, &'static str);

const C_SWAPS: [Swap; 22] = [
    ("narrower cast", "(uint16_t)", "(uint8_t)"),
    ("narrower cast", "(int16_t)", "(int8_t)"),
    ("narrower cast", "(int32_t)self->", "(uint8_t)self->"),
    ("narrower cast", "(int32_t)self->", "(int8_t)self->"),
    ("sign lost", "(int8_t)", "(uint8_t)"),
    ("sign lost", "(int32_t)self->", "(uint16_t)self->"),
    ("operator mistaken", " < ", " <= "),
    ("operator mistaken", " <= ", " < "),
    ("operator mistaken", " > ", " >= "),
    ("operator mistaken", " >= ", " > "),
    ("operator mistaken", " == ", " != "),
    ("operator mistaken", " != ", " == "),
    ("operator mistaken", " && ", " || "),
    ("operator mistaken", " || ", " && "),
    ("operator mistaken", " + ", " - "),
    ("operator mistaken", " - ", " + "),
    ("operator mistaken", " * ", " + "),
    ("operator mistaken", " += ", " = "),
    ("branch never taken", "} else if (", "} else if (false && "),
    ("branch never taken", " if (", " if (false && "),
    ("narrower storage", "uint16_t ", "uint8_t "),
    ("narrower storage", "int16_t ", "int8_t "),
];

const SV_SWAPS: [Swap; 17] = [
    ("sign lost", "$signed(32'(", "(32'("),
    ("sign lost", "logic signed [", "logic ["),
    ("operator mistaken", " < ", " <= "),
    ("operator mistaken", " <= ", " < "),
    ("operator mistaken", " > ", " >= "),
    ("operator mistaken", " >= ", " > "),
    ("operator mistaken", " == ", " != "),
    ("operator mistaken", " != ", " == "),
    ("operator mistaken", " && ", " || "),
    ("operator mistaken", " || ", " && "),
    ("operator mistaken", " + ", " - "),
    ("operator mistaken", " - ", " + "),
    ("operator mistaken", " * ", " + "),
    ("operator mistaken", "1'b1", "1'b0"),
    ("operator mistaken", "1'b0", "1'b1"),
    (
        "branch never taken",
        "end else if (",
        "end else if (1'b0 && ",
    ),
    ("branch never taken", " if (", " if (1'b0 && "),
];

/// Which lines of a file are code that runs: not a comment, a contract, a
/// directive, nor what only simulation or the formal check reads.
fn code_lines(text: &str, language: Language) -> Vec<bool> {
    let mut out = Vec::new();
    let (mut comment, mut other) = (false, false);
    for line in text.lines() {
        let t = line.trim();
        let mut code = !t.is_empty();
        match language {
            Language::C => {
                if comment || t.starts_with("/*") {
                    code = false;
                    comment = !t.contains("*/");
                } else if t.starts_with('#') {
                    code = false;
                }
            }
            Language::SystemVerilog => {
                if t.starts_with("`ifdef FORMAL") || t.starts_with("`ifndef SYNTHESIS") {
                    other = true;
                }
                code = code && !other && !t.starts_with("//") && !t.starts_with('`');
                if t.starts_with("`endif") {
                    other = false;
                }
            }
        }
        out.push(code);
    }
    out
}

/// The part of a line before its comment.
fn before_comment(line: &str, language: Language) -> usize {
    let mark = match language {
        Language::C => "/*",
        Language::SystemVerilog => "//",
    };
    line.find(mark).unwrap_or(line.len())
}

/// Every slip of a text, each made at one place. `declares` is the file with
/// the enumerations: the header, the package, or the text itself.
pub fn slips(text: &str, declares: &str, language: Language) -> Vec<Slip> {
    let lines: Vec<&str> = text.lines().collect();
    let code = code_lines(text, language);
    let enums = enumerations(&lines, &code);
    let theirs: Vec<&str> = declares.lines().collect();
    let used = enumerations(&theirs, &code_lines(declares, language));
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate().filter(|(i, _)| code[*i]) {
        let end = before_comment(line, language);
        let mut make = |kind: &'static str, what: String, new: Option<String>| {
            let mut all: Vec<&str> = lines.clone();
            match &new {
                Some(new) => all[i] = new,
                None => {
                    all.remove(i);
                }
            }
            out.push(Slip {
                kind,
                line: i + 1,
                what,
                text: all.join("\n") + "\n",
            });
        };
        let swaps: &[Swap] = match language {
            Language::C => &C_SWAPS,
            Language::SystemVerilog => &SV_SWAPS,
        };
        for (kind, from, to) in swaps {
            for at in places(&line[..end], from) {
                // Only the storage of the object: its members have one
                // declaration a line, without a value.
                let member = line.trim_end().ends_with(';') && !line.contains(['=', '(']);
                if *kind == "narrower storage" && !member {
                    continue;
                }
                let new = format!("{}{to}{}", &line[..at], &line[at + from.len()..]);
                make(
                    kind,
                    format!("{} for {}", to.trim(), from.trim()),
                    Some(new),
                );
            }
        }
        if language == Language::SystemVerilog {
            for (at, width) in casts(&line[..end]) {
                let old = format!("{width}'(");
                let new = format!("{}{}'({}", &line[..at], width - 1, &line[at + old.len()..]);
                make(
                    "narrower cast",
                    format!("{}'( for {old}", width - 1),
                    Some(new),
                );
            }
            if let Some((at, top)) = register(line) {
                let old = format!("[{top}:0]");
                let new = format!("{}[{}:0]{}", &line[..at], top - 1, &line[at + old.len()..]);
                make(
                    "narrower storage",
                    format!("[{}:0] for {old}", top - 1),
                    Some(new),
                );
            }
        }
        if let Some(new) = swapped(&line[..end]) {
            let what = "the sides of a subtraction".to_string();
            make(
                "operands swapped",
                what,
                Some(format!("{new}{}", &line[end..])),
            );
        }
        for (at, digits) in numbers(&line[..end], language) {
            let n: u64 = digits.parse().unwrap_or(0);
            let new = format!("{}{}{}", &line[..at], n + 1, &line[at + digits.len()..]);
            make("number off by one", format!("{} for {n}", n + 1), Some(new));
        }
        let t = line[..end].trim();
        if t.ends_with(';') && t.contains('=') && !t.contains("for (") && !t.starts_with("assign") {
            make("line left out", t.to_string(), None);
        }
        let declared = enums.iter().any(|e| i >= e.first && i <= e.last);
        for e in used.iter().filter(|e| !declared && e.names.len() > 1) {
            for (k, name) in e.names.iter().enumerate() {
                for at in words(&line[..end], name) {
                    let other = &e.names[(k + 1) % e.names.len()];
                    let new = format!("{}{other}{}", &line[..at], &line[at + name.len()..]);
                    make("another constant", format!("{other} for {name}"), Some(new));
                }
            }
        }
    }
    for e in &enums {
        for k in 1..e.names.len() {
            let i = e.at[k];
            let (name, code) = (&e.names[k], k - 1);
            let mut all: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
            all[i] = all[i].replacen(name.as_str(), &format!("{name} = {code}"), 1);
            out.push(Slip {
                kind: "two values with one code",
                line: i + 1,
                what: format!("{name} has the code of {}", e.names[code]),
                text: all.join("\n") + "\n",
            });
        }
    }
    out
}

/// The mistakes of a wrong printer: each everywhere in the text, contracts
/// and formal section included.
pub fn habits(text: &str, language: Language) -> Vec<Slip> {
    let wrong: &[Swap] = match language {
        Language::C => &[
            ("narrower cast", "(uint16_t)", "(uint8_t)"),
            ("narrower cast", "(int32_t)", "(int8_t)"),
            ("sign lost", "(int32_t)", "(uint16_t)"),
            ("operator mistaken", " <= ", " < "),
            ("operator mistaken", " < ", " <= "),
            ("operator mistaken", " >= ", " > "),
            ("operator mistaken", " > ", " >= "),
            ("operator mistaken", " - ", " + "),
            ("operator mistaken", " + ", " - "),
            ("operator mistaken", " && ", " || "),
            ("another constant", "_REFUSED", "_NOT_ALLOWED"),
            ("another constant", "_NOT_ALLOWED", "_REFUSED"),
        ],
        Language::SystemVerilog => &[
            ("sign lost", "$signed(32'(", "(32'("),
            ("sign lost", "logic signed [31:0]", "logic [31:0]"),
            ("operator mistaken", " <= 32'sd", " < 32'sd"),
            ("operator mistaken", " < 32'sd", " <= 32'sd"),
            ("operator mistaken", " >= ", " > "),
            ("operator mistaken", " > ", " >= "),
            ("operator mistaken", " - ", " + "),
            ("operator mistaken", " + ", " - "),
            ("operator mistaken", " && ", " || "),
            ("another constant", "_REFUSED", "_NOT_ALLOWED"),
            ("another constant", "_NOT_ALLOWED", "_REFUSED"),
            ("line left out", "alarm <= alarm_d;", ""),
        ],
    };
    let declared = |line: &str| {
        // The names of the enumeration stay: only their uses are mistaken.
        let t = line.trim();
        t.split([',', ' ']).next().is_some_and(|w| {
            w.len() > 1
                && w.chars()
                    .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
        })
    };
    let made = wrong.iter().filter_map(|(kind, from, to)| {
        let new: Vec<String> = text
            .lines()
            .map(|l| {
                if *kind == "another constant" && declared(l) {
                    l.to_string()
                } else {
                    l.replace(from, to)
                }
            })
            .collect();
        let new = new.join("\n") + "\n";
        (new != text).then(|| Slip {
            kind,
            line: 0,
            what: if to.is_empty() {
                format!("`{from}` left out")
            } else {
                format!("`{}` written for `{}`", to.trim(), from.trim())
            },
            text: new,
        })
    });
    made.collect()
}

fn places(line: &str, part: &str) -> Vec<usize> {
    line.match_indices(part).map(|(i, _)| i).collect()
}

fn is_word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// Where a name is, as a whole word.
fn words(line: &str, name: &str) -> Vec<usize> {
    let whole = |i: &usize| {
        !is_word(line[..*i].chars().next_back()) && !is_word(line[i + name.len()..].chars().next())
    };
    places(line, name).into_iter().filter(whole).collect()
}

/// The casts to a width of SystemVerilog, but those to 32 bits: `13'(`.
fn casts(line: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for at in places(line, "'(") {
        let start = line[..at].rfind(|c: char| !c.is_ascii_digit());
        let start = start.map_or(0, |i| i + 1);
        if let Ok(width) = line[start..at].parse::<usize>()
            && width != 32
            && width > 1
        {
            out.push((start, width));
        }
    }
    out
}

/// The width of a register or of its next value: `logic [12:0] total,`.
fn register(line: &str) -> Option<(usize, usize)> {
    let at = line.find('[')?;
    let top = line[at + 1..].split(':').next()?.parse::<usize>().ok()?;
    let declares =
        line.trim_start().starts_with("output logic") || line.trim_start().starts_with("logic");
    (declares && top > 0 && line[at..].starts_with(&format!("[{top}:0]"))).then_some((at, top))
}

/// The two sides of a line's first subtraction the other way round.
fn swapped(line: &str) -> Option<String> {
    let at = line.find(" - ")?;
    let (left, right) = (&line[..at], &line[at + 3..]);
    let depth = |c: char| match c {
        ')' | ']' => 1,
        '(' | '[' => -1,
        _ => 0,
    };
    // Back to the parenthesis or the space that the left side starts after.
    let mut open = 0;
    let mut start = left.len();
    for (i, c) in left.char_indices().rev() {
        open += depth(c);
        if open < 0 || (open == 0 && c == ' ') {
            break;
        }
        start = i;
    }
    let mut open = 0;
    let mut end = 0;
    for (i, c) in right.char_indices() {
        open -= depth(c);
        if open < 0 || (open == 0 && (c == ' ' || c == ';' || c == ',')) {
            break;
        }
        end = i + c.len_utf8();
    }
    let (a, b) = (&left[start..], &right[..end]);
    (a != b).then(|| format!("{}{b} - {a}{}", &left[..start], &right[end..]))
}

/// The decimal numbers of a line, by where their digits start: not those
/// within a name, a type or a width.
fn numbers(line: &str, language: Language) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    let bytes = line.as_bytes();
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let end = line[i..].find(|c: char| !c.is_ascii_digit());
        let end = end.map_or(line.len(), |n| i + n);
        let before = line[..i].chars().next_back();
        let after = line[end..].chars().next();
        let value = match language {
            // `100`, `5U`; in brackets, only an index.
            Language::C => !is_word(before) && (!is_word(after) || after == Some('U')),
            // `32'sd100`: the digits after the base.
            Language::SystemVerilog => line[..i].ends_with("'sd") || line[..i].ends_with("'d"),
        };
        if value {
            out.push((i, line[i..end].to_string()));
        }
        i = end;
    }
    out
}

struct Enumeration {
    first: usize,
    last: usize,
    names: Vec<String>,
    /// The line of each name.
    at: Vec<usize>,
}

/// The enumerations a file declares, one name a line.
fn enumerations(lines: &[&str], code: &[bool]) -> Vec<Enumeration> {
    let mut out = Vec::new();
    let mut open: Option<Enumeration> = None;
    for (i, line) in lines.iter().enumerate() {
        if line.trim_start().starts_with("typedef enum") {
            open = Some(Enumeration {
                first: i,
                last: i,
                names: Vec::new(),
                at: Vec::new(),
            });
            continue;
        }
        if line.trim_start().starts_with('}') {
            if let Some(mut e) = open.take() {
                e.last = i;
                out.push(e);
            }
            continue;
        }
        if let Some(e) = &mut open
            && code[i]
        {
            let name = line.trim().split([',', ' ']).next().unwrap_or("");
            if !name.is_empty() {
                e.names.push(name.to_string());
                e.at.push(i);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(text: &str, language: Language, kind: &str) -> Vec<String> {
        let all = slips(text, text, language).into_iter();
        all.filter(|s| s.kind == kind).map(|s| s.text).collect()
    }

    #[test]
    fn each_kind_changes_the_code_and_not_the_comments() {
        let c = "/* a < b */\nif (self->x < 4) { /* 4 < 5 */\n    next.x = (uint16_t)(self->x - dose);\n";
        assert_eq!(made(c, Language::C, "operator mistaken").len(), 2);
        assert_eq!(
            made(c, Language::C, "operands swapped"),
            [
                "/* a < b */\nif (self->x < 4) { /* 4 < 5 */\n    next.x = (uint16_t)(dose - self->x);\n"
            ]
        );
        assert_eq!(
            made(c, Language::C, "line left out"),
            ["/* a < b */\nif (self->x < 4) { /* 4 < 5 */\n"]
        );
        assert_eq!(made(c, Language::C, "number off by one").len(), 1);
    }

    #[test]
    fn two_states_with_one_code() {
        let c = "typedef enum {\n    A_ONE, /**< One. */\n    A_TWO, /**< Two. */\n} a_t;\n";
        assert_eq!(
            made(c, Language::C, "two values with one code"),
            ["typedef enum {\n    A_ONE, /**< One. */\n    A_TWO = 0, /**< Two. */\n} a_t;\n"]
        );
    }

    #[test]
    fn widths_of_a_circuit() {
        let v = "    output logic [12:0] total, // x\n    total_d = 13'($signed(32'(total)) + 32'sd1);\n";
        assert_eq!(
            made(v, Language::SystemVerilog, "narrower storage").len(),
            1
        );
        assert_eq!(made(v, Language::SystemVerilog, "narrower cast").len(), 1);
        assert_eq!(made(v, Language::SystemVerilog, "sign lost").len(), 1);
    }
}
