//! Python expressions laid out as `ruff format` lays them out (88 columns,
//! or the profile's `line_length`), for the Python cartridges,
//! so the generated package is already formatted: no formatter runs when
//! generating, and the output is the same everywhere.
//!
//! An expression that fits on its line stays there. Otherwise its last
//! brackets open a block: the arguments of a call or a subscript on one
//! indented line when they fit, else (and always for the items of a tuple
//! or a list) one item per line with a trailing comma, each laid out the
//! same way. A single item gets no comma (except a one-item tuple's own),
//! and a comprehension puts its `for` clause on a line of its own. A long
//! text is split at its spaces, in parentheses.

use std::cell::Cell;
use std::fmt::Write as _;

/// The widest line of ruff's default layout.
pub const WIDTH: usize = 88;

thread_local! {
    static LINE: Cell<usize> = const { Cell::new(WIDTH) };
}

/// The widest line of the package being generated.
pub fn width() -> usize {
    LINE.with(Cell::get)
}

/// Runs `f` with lines of at most `w` characters (the profile's
/// `line_length`), then restores the width: the output depends on the
/// input only.
pub fn with_width<T>(w: usize, f: impl FnOnce() -> T) -> T {
    let old = LINE.with(|l| l.replace(w));
    let out = f();
    LINE.with(|l| l.set(old));
    out
}

/// An expression, as far as its layout goes.
#[derive(Clone, Debug)]
pub enum Py {
    /// Text that is never broken: a name, a literal.
    Atom(String),
    /// `head(items)`, `head[items]`, `(items)`: `open` ends with the bracket.
    Group {
        open: String,
        items: Vec<Py>,
        close: &'static str,
        /// A one-item tuple: its comma stays.
        tuple: bool,
        /// A tuple or a list: never its items on one indented line.
        literal: bool,
    },
    /// `name=value`, `key: value`: the words before the value end with
    /// their `=` or `: `.
    Keyword(String, Box<Py>),
    /// A text, given unescaped: split at its spaces when it is too long.
    Text(String),
    /// `element for x in xs`, the contents of a comprehension.
    For(Box<Py>, String),
}

impl From<String> for Py {
    fn from(s: String) -> Py {
        Py::Atom(s)
    }
}

impl From<&str> for Py {
    fn from(s: &str) -> Py {
        Py::Atom(s.to_string())
    }
}

/// `head(a, b)`.
pub fn call(head: &str, items: Vec<Py>) -> Py {
    Py::Group {
        open: format!("{head}("),
        items,
        close: ")",
        tuple: false,
        literal: false,
    }
}

/// `(a, b)`, `(a,)`.
pub fn tuple(items: Vec<Py>) -> Py {
    Py::Group {
        tuple: items.len() == 1,
        open: "(".into(),
        items,
        close: ")",
        literal: true,
    }
}

/// `head[a, b]`.
pub fn subscript(head: &str, items: Vec<Py>) -> Py {
    Py::Group {
        open: format!("{head}["),
        items,
        close: "]",
        tuple: false,
        literal: false,
    }
}

/// `{a, b}`: a set, or a dictionary of [`pair`]s.
pub fn set(items: Vec<Py>) -> Py {
    Py::Group {
        open: "{".into(),
        items,
        close: "}",
        tuple: false,
        literal: true,
    }
}

/// `[a, b]`.
pub fn list(items: Vec<Py>) -> Py {
    Py::Group {
        open: "[".into(),
        items,
        close: "]",
        tuple: false,
        literal: true,
    }
}

/// `name=value`.
pub fn keyword(name: &str, value: impl Into<Py>) -> Py {
    Py::Keyword(format!("{name}="), Box::new(value.into()))
}

/// `key: value`, an item of a dictionary or a parameter with its type.
pub fn pair(key: &str, value: impl Into<Py>) -> Py {
    Py::Keyword(format!("{key}: "), Box::new(value.into()))
}

/// A text as a literal, split when it is too long.
pub fn text(s: &str) -> Py {
    Py::Text(s.to_string())
}

/// A Python string literal: in double quotes with JSON's escapes, which are
/// Python's; in single ones when that escapes fewer quotes, as ruff does.
pub fn lit(text: &str) -> String {
    let double = serde_json::to_string(text).expect("a string is JSON");
    if text.matches('"').count() <= text.matches('\'').count() {
        return double;
    }
    // Every `\"` of the JSON is a quote of the text: the backslashes of the
    // text are doubled, so an odd run ends in the one that escapes.
    let mut out = String::from("'");
    let mut chars = double[1..double.len() - 1].chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('"') => out.push('"'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => unreachable!("JSON ends no string in a backslash"),
            },
            '\'' => out.push_str("\\'"),
            _ => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// `[element for clause]`.
pub fn list_for(element: Py, clause: &str) -> Py {
    Py::Group {
        open: "[".into(),
        items: vec![Py::For(Box::new(element), clause.to_string())],
        close: "]",
        tuple: false,
        literal: false,
    }
}

/// `head(element for clause)`: a generator, the only argument.
pub fn call_for(head: &str, element: Py, clause: &str) -> Py {
    call(head, vec![Py::For(Box::new(element), clause.to_string())])
}

impl Py {
    /// On one line.
    pub fn flat(&self) -> String {
        match self {
            Py::Atom(s) => s.clone(),
            Py::Group {
                open,
                items,
                close,
                tuple,
                ..
            } => format!(
                "{open}{}{}{close}",
                join(items),
                if *tuple { "," } else { "" }
            ),
            Py::Text(s) => lit(s),
            Py::Keyword(name, value) => format!("{name}{}", value.flat()),
            Py::For(element, clause) => format!("{} for {clause}", element.flat()),
        }
    }
}

fn join(items: &[Py]) -> String {
    items.iter().map(Py::flat).collect::<Vec<_>>().join(", ")
}

fn fits(line: &str) -> bool {
    line.chars().count() <= width()
}

/// The lines of `prefix` + the expression + `suffix` at `indent`, each
/// ending with a newline.
pub fn lines(e: &Py, indent: &str, prefix: &str, suffix: &str) -> String {
    let one = format!("{indent}{prefix}{}{suffix}", e.flat());
    if fits(&one) {
        return one + "\n";
    }
    match e {
        Py::Atom(_) => one + "\n",
        Py::Keyword(name, value) => lines(value, indent, &format!("{prefix}{name}"), suffix),
        Py::Text(s) => split(s, indent, prefix, suffix),
        Py::For(element, clause) => {
            let mut s = lines(element, indent, prefix, "");
            let _ = writeln!(s, "{indent}for {clause}{suffix}");
            s
        }
        Py::Group {
            open,
            items,
            close,
            tuple,
            literal,
        } => {
            let inner = format!("{indent}    ");
            let mut s = format!("{indent}{prefix}{open}\n");
            match &items[..] {
                [] => {}
                [only] => s.push_str(&lines(only, &inner, "", if *tuple { "," } else { "" })),
                _ => {
                    let body = format!("{inner}{}", join(items));
                    if !literal && fits(&body) {
                        let _ = writeln!(s, "{body}");
                    } else {
                        for item in items {
                            s.push_str(&lines(item, &inner, "", ","));
                        }
                    }
                }
            }
            let _ = writeln!(s, "{indent}{close}{suffix}");
            s
        }
    }
}

/// A text too long for its line: in parentheses on one line, or on several,
/// each ending with the space it was split at.
fn split(s: &str, indent: &str, prefix: &str, suffix: &str) -> String {
    let inner = format!("{indent}    ");
    let mut parts = vec![String::new()];
    for word in s.split_inclusive(' ') {
        let last = parts.last_mut().expect("a part");
        if last.is_empty() || fits(&format!("{inner}{}", lit(&format!("{last}{word}")))) {
            last.push_str(word);
        } else {
            parts.push(word.to_string());
        }
    }
    let mut out = format!("{indent}{prefix}(\n");
    for part in parts {
        let _ = writeln!(out, "{inner}{}", lit(&part));
    }
    let _ = writeln!(out, "{indent}){suffix}");
    out
}

/// `name: type = default` at `indent`, a field of a class: when only the
/// default passes the end of the line, it is what goes in parentheses.
pub fn field(indent: &str, name: &str, ty: Py, default: Option<&str>) -> String {
    let typed = pair(name, ty);
    let Some(default) = default else {
        return statement(indent, "", &typed);
    };
    let head = format!("{indent}{} = ", typed.flat());
    if !fits(&format!("{head}{default}")) && fits(&format!("{head}(")) {
        return format!("{head}(\n{indent}    {default}\n{indent})\n");
    }
    lines(&typed, indent, "", &format!(" = {default}"))
}

/// A function's `def` line at `indent`: on one line when it fits, else its
/// parameters on one indented line, else one per line with a trailing
/// comma, each with its default (empty: none) after its type.
pub fn def(indent: &str, name: &str, params: &[(Py, String)], result: &str) -> String {
    let flat: Vec<String> = params
        .iter()
        .map(|(p, default)| p.flat() + default)
        .collect();
    let one = format!("{indent}def {name}({}) -> {result}:", flat.join(", "));
    if fits(&one) {
        return one + "\n";
    }
    let inner = format!("{indent}    ");
    let body = format!("{inner}{}", flat.join(", "));
    let mut s = format!("{indent}def {name}(\n");
    // A lone parameter keeps its comma.
    if fits(&body) && params.len() > 1 {
        let _ = writeln!(s, "{body}");
    } else {
        for (p, default) in params {
            s.push_str(&lines(p, &inner, "", &format!("{default},")));
        }
    }
    let _ = writeln!(s, "{indent}) -> {result}:");
    s
}

/// `from MODULE import A, B`: on one line when it fits, else one name per
/// line in parentheses.
pub fn import_from(module: &str, names: &[String]) -> String {
    let one = format!("from {module} import {}", names.join(", "));
    if fits(&one) {
        return one + "\n";
    }
    let mut s = format!("from {module} import (\n");
    for n in names {
        let _ = writeln!(s, "    {n},");
    }
    s.push_str(")\n");
    s
}

/// A docstring at `indent`, wrapped to the line width: one line when it
/// fits, or when its text takes one line (ruff then closes it there).
/// Paragraphs are separated by blank lines.
pub fn doc(text: &str, indent: &str) -> String {
    let text = &crate::doc::python(text);
    let one = format!("{indent}\"\"\"{text}\"\"\"\n");
    if one.chars().count() <= width() && !text.contains('\n') {
        return one;
    }
    // Room for closing quotes: a docstring that does not fit on one line
    // takes two at least, as ruff and black keep it.
    let width = width() - 3 - indent.len();
    let mut out = String::new();
    for (n, paragraph) in text.split("\n\n").enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let mut line = if n == 0 {
            "\"\"\"".to_string()
        } else {
            String::new()
        };
        let mut empty = true;
        for word in paragraph.split_whitespace() {
            if !empty && line.chars().count() + 1 + word.chars().count() > width {
                let _ = writeln!(out, "{indent}{line}");
                line.clear();
                empty = true;
            }
            if !empty || (line.ends_with('"') && word.starts_with('"')) {
                line.push(' ');
            }
            line.push_str(word);
            empty = false;
        }
        let _ = writeln!(out, "{indent}{line}");
    }
    // Text on one line: ruff closes the docstring on it, however long.
    if out.lines().count() == 1 {
        let line = out.trim_end_matches('\n');
        // A last quote stands apart from the closing ones.
        let space = if line.ends_with('"') { " " } else { "" };
        return format!("{line}{space}\"\"\"\n");
    }
    let _ = writeln!(out, "{indent}\"\"\"");
    out
}

/// A statement: `prefix` + the expression at `indent`.
pub fn statement(indent: &str, prefix: &str, e: &Py) -> String {
    lines(e, indent, prefix, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_set_has_one_item_per_line() {
        let names: Vec<Py> = (1..=9).map(|n| Py::from(format!("\"Class{n}\""))).collect();
        let set = call("frozenset", vec![self::set(names)]);
        let out = lines(&set, "        ", "", ",");
        assert!(
            out.starts_with("        frozenset(\n            {\n                \"Class1\",\n"),
            "{out}"
        );
        assert!(out.ends_with("            }\n        ),\n"), "{out}");
        // Wider lines: on one line.
        let wide = with_width(200, || lines(&set, "        ", "", ","));
        assert_eq!(wide.lines().count(), 1, "{wide}");
        assert_eq!(width(), WIDTH);
    }

    #[test]
    fn a_long_text_is_split_at_its_spaces() {
        let field = |s: &str| lines(&keyword("description", text(s)), "        ", "", ",");
        assert_eq!(field("Short."), "        description=\"Short.\",\n");
        // It fits alone on its line: one literal.
        let one = "Rounding: how a label rounds its value; one of Down, Nearest, Up, x.";
        assert_eq!(
            field(one),
            format!("        description=(\n            \"{one}\"\n        ),\n")
        );
        let long = format!("{one} It \"never\" rounds twice.");
        let out = field(&long);
        assert!(out.lines().all(|l| l.chars().count() <= WIDTH), "{out}");
        let joined: String = out
            .lines()
            .filter_map(|l| {
                let l = l.trim();
                let quote = l.chars().next().filter(|c| "'\"".contains(*c))?;
                l.strip_prefix(quote)?.strip_suffix(quote)
            })
            .collect();
        assert_eq!(joined, long);
    }

    #[test]
    fn a_literal_escapes_as_few_quotes_as_it_can() {
        assert_eq!(lit("plain"), r#""plain""#);
        assert_eq!(lit("it's"), r#""it's""#);
        assert_eq!(lit(r#"a "b""#), r#"'a "b"'"#);
        assert_eq!(lit(r#""it's""#), r#"'"it\'s"'"#);
        assert_eq!(lit(r#"\" \ "#), r#"'\\" \\ '"#);
        assert_eq!(lit("a\n\"b\""), "'a\\n\"b\"'");
    }

    #[test]
    fn a_docstring_is_closed_by_its_own_quotes_only() {
        assert_eq!(doc("Plain.", ""), "\"\"\"Plain.\"\"\"\n");
        for text in [
            "\"",
            "ends with a \"quote\"",
            "a \"\"\" b",
            "ends \\",
            &format!("\"{}\"", "long ".repeat(30)),
            &format!("{}\"\"\"", "x".repeat(85)),
        ] {
            let out = doc(text, "    ");
            let inner = out.trim();
            let inner = inner
                .strip_prefix("\"\"\"")
                .and_then(|t| t.strip_suffix("\"\"\""));
            let inner = inner.unwrap_or_else(|| panic!("{out}"));
            // What is left opens or closes nothing, and escapes no quote.
            let plain = inner.replace("\\\\", "").replace("\\\"", "");
            assert!(!plain.contains("\"\"\""), "{out}");
            assert!(!plain.ends_with(['"', '\\']), "{out}");
        }
    }

    #[test]
    fn as_ruff_lays_them_out() {
        let filter = |field: &str, value: &str| {
            call(
                "query.where",
                vec![keyword(
                    "filter",
                    call(
                        "FieldFilter",
                        vec![field.into(), "\">=\"".into(), value.into()],
                    ),
                )],
            )
        };
        assert_eq!(
            statement("        ", "query = ", &filter("\"seconds\"", "minimum")),
            "        query = query.where(filter=FieldFilter(\"seconds\", \">=\", minimum))\n"
        );
        assert_eq!(
            statement(
                "        ",
                "query = ",
                &filter("\"observed\"", "another_quite_long_parameter_name_too_lo")
            ),
            "        query = query.where(\n            filter=FieldFilter(\n                \"observed\", \">=\", another_quite_long_parameter_name_too_lo\n            )\n        )\n"
        );
        assert_eq!(
            statement(
                "        ",
                "query = ",
                &filter(
                    "\"measured_value_in_some_unit\"",
                    "very_long_parameter_name_for_testing"
                )
            ),
            "        query = query.where(\n            filter=FieldFilter(\n                \"measured_value_in_some_unit\",\n                \">=\",\n                very_long_parameter_name_for_testing,\n            )\n        )\n"
        );
        let wrap = list_for(
            call(
                "_wrap",
                vec![
                    "model.EXPERIMENTAL_OBSERVATION".into(),
                    "ExperimentalObservation".into(),
                    "snap".into(),
                ],
            ),
            "snap in query.stream()",
        );
        assert_eq!(
            statement("        ", "return ", &wrap),
            "        return [\n            _wrap(model.EXPERIMENTAL_OBSERVATION, ExperimentalObservation, snap)\n            for snap in query.stream()\n        ]\n"
        );
        assert_eq!(
            lines(
                &tuple(vec!["Value(name=\"a\")".into()]),
                "    ",
                "\"q\": ",
                ","
            ),
            "    \"q\": (Value(name=\"a\"),),\n"
        );
    }
}
