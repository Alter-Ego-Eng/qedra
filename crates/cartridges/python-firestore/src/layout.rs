//! Python expressions laid out as `ruff format` lays them out (88 columns,
//! or the profile's `line_length`),
//! so the generated package is already formatted: no formatter runs when
//! generating, and the output is the same everywhere.
//!
//! An expression that fits on its line stays there. Otherwise its last
//! brackets open a block: the arguments of a call or a subscript on one
//! indented line when they fit, else (and always for the items of a tuple
//! or a list) one item per line with a trailing comma, each laid out the
//! same way. A single item gets no comma (except a one-item tuple's own),
//! and a comprehension puts its `for` clause on a line of its own.

use std::cell::Cell;
use std::fmt::Write as _;

/// The widest line of ruff's default layout.
pub(crate) const WIDTH: usize = 88;

thread_local! {
    static LINE: Cell<usize> = const { Cell::new(WIDTH) };
}

/// The widest line of the package being generated.
pub(crate) fn width() -> usize {
    LINE.with(Cell::get)
}

/// Runs `f` with lines of at most `w` characters (`[firestore]
/// line_length`), then restores the width: the output depends on the
/// input only.
pub(crate) fn with_width<T>(w: usize, f: impl FnOnce() -> T) -> T {
    let old = LINE.with(|l| l.replace(w));
    let out = f();
    LINE.with(|l| l.set(old));
    out
}

/// An expression, as far as its layout goes.
#[derive(Clone, Debug)]
pub(crate) enum Py {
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
    /// `name=value`.
    Keyword(String, Box<Py>),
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
pub(crate) fn call(head: &str, items: Vec<Py>) -> Py {
    Py::Group {
        open: format!("{head}("),
        items,
        close: ")",
        tuple: false,
        literal: false,
    }
}

/// `(a, b)`, `(a,)`.
pub(crate) fn tuple(items: Vec<Py>) -> Py {
    Py::Group {
        tuple: items.len() == 1,
        open: "(".into(),
        items,
        close: ")",
        literal: true,
    }
}

/// `head[a, b]`.
pub(crate) fn subscript(head: &str, items: Vec<Py>) -> Py {
    Py::Group {
        open: format!("{head}["),
        items,
        close: "]",
        tuple: false,
        literal: false,
    }
}

/// `{a, b}`: a set.
pub(crate) fn set(items: Vec<Py>) -> Py {
    Py::Group {
        open: "{".into(),
        items,
        close: "}",
        tuple: false,
        literal: true,
    }
}

/// `[a, b]`.
pub(crate) fn list(items: Vec<Py>) -> Py {
    Py::Group {
        open: "[".into(),
        items,
        close: "]",
        tuple: false,
        literal: true,
    }
}

/// `name=value`.
pub(crate) fn keyword(name: &str, value: impl Into<Py>) -> Py {
    Py::Keyword(name.to_string(), Box::new(value.into()))
}

/// `[element for clause]`.
pub(crate) fn list_for(element: Py, clause: &str) -> Py {
    Py::Group {
        open: "[".into(),
        items: vec![Py::For(Box::new(element), clause.to_string())],
        close: "]",
        tuple: false,
        literal: false,
    }
}

/// `head(element for clause)`: a generator, the only argument.
pub(crate) fn call_for(head: &str, element: Py, clause: &str) -> Py {
    call(head, vec![Py::For(Box::new(element), clause.to_string())])
}

impl Py {
    /// On one line.
    pub(crate) fn flat(&self) -> String {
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
            Py::Keyword(name, value) => format!("{name}={}", value.flat()),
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
pub(crate) fn lines(e: &Py, indent: &str, prefix: &str, suffix: &str) -> String {
    let one = format!("{indent}{prefix}{}{suffix}", e.flat());
    if fits(&one) {
        return one + "\n";
    }
    match e {
        Py::Atom(_) => one + "\n",
        Py::Keyword(name, value) => lines(value, indent, &format!("{prefix}{name}="), suffix),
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

/// A statement: `prefix` + the expression at `indent`.
pub(crate) fn statement(indent: &str, prefix: &str, e: &Py) -> String {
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
