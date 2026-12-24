//! The canonical text of a transformation: one spelling per construct,
//! parentheses where a value would otherwise seem to run on.

use super::super::names::words;
use super::variable;
use crate::transformation::{Naming, Relation, Term, Transformation};

/// The canonical text of a transformation.
pub fn print(t: &Transformation) -> String {
    let mut s = format!(
        "Transformation {}, version {}, from {} to {}.\n",
        t.name,
        t.version,
        t.sources.join(" and "),
        t.target
    );
    desc(&mut s, &t.description, "");
    for d in &t.derived {
        s.push_str(&format!(
            "\nThe {} of {} {}{} {} {}.\n",
            words(&d.name),
            article(&d.class),
            d.class,
            d.model
                .as_ref()
                .map_or(String::new(), |m| format!(" of {m}")),
            if d.many { "are" } else { "is" },
            term(&d.value)
        ));
        desc(&mut s, &d.description, "");
    }
    for r in &t.refusals {
        s.push_str(&format!("\nRefuse {} {}", article(&r.class), r.class));
        if let Some(m) = &r.model {
            s.push_str(&format!(" of {m}"));
        }
        if let Some(e) = &r.element {
            s.push_str(&format!(" at {}", primary(e)));
        }
        s.push_str(&format!(
            " if {}: {}.\n",
            condition_text(&r.condition),
            term(&r.message)
        ));
        desc(&mut s, &r.description, "");
    }
    for m in &t.mappings {
        let sources: Vec<String> = m
            .sources
            .iter()
            .map(|src| {
                let mut x = match &src.model {
                    Some(m) => format!("{} {} of {m}", article(&src.class), src.class),
                    None => format!("{} {}", article(&src.class), src.class),
                };
                if src.variable != variable(&src.class) {
                    x.push_str(&format!(" (the {})", words(&src.variable)));
                }
                x
            })
            .collect();
        s.push_str(&format!(
            "\nMake {} {}{} from {}{}{}\n",
            article(&m.made),
            m.made,
            label_text(&m.label),
            sources.join(" and "),
            m.condition
                .as_ref()
                .map(|c| format!(" when {}", condition_text(c)))
                .unwrap_or_default(),
            if m.items.is_empty() { "." } else { ":" }
        ));
        desc(&mut s, &m.description, "");
        for i in &m.items {
            s.push_str(&format!("  - {}: {}\n", words(&i.field), term(&i.value)));
            desc(&mut s, &i.description, "    ");
        }
    }
    s
}

/// "a" or "an", by the sound of the word (`a Unit`, `an Order`), as models
/// write it.
fn article(class: &str) -> &'static str {
    crate::tuml::print::article(class, false)
}

fn desc(s: &mut String, d: &Option<String>, indent: &str) {
    if let Some(d) = d {
        for line in d.lines() {
            if line.is_empty() {
                s.push_str(&format!("{indent}>\n"));
            } else {
                s.push_str(&format!("{indent}> {line}\n"));
            }
        }
    }
}

fn term(t: &Term) -> String {
    match t {
        Term::Var { name } => format!("the {}", words(name)),
        Term::Nav {
            name,
            object,
            distinct,
        } => format!(
            "the {}{} of {}",
            if *distinct { "distinct " } else { "" },
            words(name),
            operand(object)
        ),
        Term::First { list } => format!("the first of {}", operand(list)),
        Term::Last { list } => format!("the last of {}", operand(list)),
        Term::Before { list, item } => {
            format!("the part of {} before {}", operand(list), operand(item))
        }
        Term::Concatenation { list } => format!("the concatenation of {}", operand(list)),
        Term::Decimal { count, decimals } => format!(
            "the decimal of {} with decimals {}",
            operand(count),
            operand(decimals)
        ),
        Term::Count { list } => format!("the number of {}", operand(list)),
        Term::ForEach {
            variable,
            list,
            second_variable,
            second_list,
            condition,
            body,
        } => {
            // A list or condition before the comma that ends with a `from`
            // list would take the comma as its own (`for each x of (a Y
            // from the z), …`).
            let mut s = format!("for each {} of {}", words(variable), closed(list));
            if let (Some(v), Some(l)) = (second_variable, second_list) {
                s.push_str(&format!(" and each {} of {}", words(v), closed(l)));
            }
            if let Some(c) = condition {
                let c = if condition_open(c) {
                    format!("({})", condition_text(c))
                } else {
                    condition_text(c)
                };
                s.push_str(&format!(" such that {c}"));
            }
            s.push_str(&format!(", {}", primary(body)));
            s
        }
        Term::Lookup { class, ids, each } => format!(
            "{} {class} identified by {}",
            if *each { "each" } else { "the" },
            primary(ids)
        ),
        Term::Each {
            variable,
            list,
            condition,
            key,
        } => {
            let mut s = format!("each {} of {}", words(variable), primary(list));
            if let Some(c) = condition {
                s.push_str(&format!(" such that {}", condition_text(c)));
            }
            if let Some(k) = key {
                s.push_str(&format!(" sorted by {}", primary(k)));
            }
            s
        }
        Term::Make {
            made,
            label,
            sources,
        } => {
            // A source before `, and` that ends with a `from` list of its
            // own would take the next source.
            let s: Vec<String> = sources
                .iter()
                .enumerate()
                .map(|(k, t)| {
                    if k + 1 < sources.len() {
                        closed(t)
                    } else {
                        primary(t)
                    }
                })
                .collect();
            format!(
                "{} {made}{} from {}",
                article(made),
                label_text(label),
                s.join(", and ")
            )
        }
        Term::Instance {
            made,
            fields,
            values,
        } => {
            let settings: Vec<String> = fields
                .iter()
                .zip(values)
                .map(|(f, v)| {
                    if open(v) {
                        format!("{} ({})", words(f), term(v))
                    } else {
                        format!("{} {}", words(f), setting(v))
                    }
                })
                .collect();
            let text = match settings.split_last() {
                Some((last, rest)) if !rest.is_empty() => {
                    format!("{} and {last}", rest.join(", "))
                }
                _ => settings.join(""),
            };
            format!("{} {made} with {text}", article(made))
        }
        Term::IntTerm { value } if *value < 0 => format!("negative {}", -value),
        Term::Opposite { part } => format!("negative {}", operand(part)),
        // Read from the left: `a minus b minus c` is `(a minus b) minus c`.
        Term::Difference { left, right } => match &**left {
            Term::Difference { .. } => format!("{} minus {}", term(left), operand(right)),
            _ => format!("{} minus {}", operand(left), operand(right)),
        },
        Term::IntTerm { value } => value.to_string(),
        Term::TextTerm { value } if value == "\n" => "a new line".to_string(),
        Term::TextTerm { value } if value == "\n\n" => "a blank line".to_string(),
        Term::TextTerm { value } => quoted(value),
        Term::TextsTerm { values } => {
            let quoted: Vec<String> = values.iter().map(String::as_str).map(quoted).collect();
            match quoted.split_last() {
                Some((last, rest)) if !rest.is_empty() => {
                    format!("the texts {} and {last}", rest.join(", "))
                }
                _ => format!("the texts {}", quoted.join("")),
            }
        }
        Term::TruthTerm { value } => value.to_string(),
        Term::Indented { text, by } => format!("{} indented by {by}", operand(text)),
        Term::Nothing => "nothing".to_string(),
        Term::Join { parts } => parts
            .iter()
            .enumerate()
            .map(|(i, p)| match p {
                Term::ForEach { .. } | Term::Join { .. } => format!("({})", term(p)),
                // A condition at its end would take the next part as its
                // own: `such that the rank is equal to 3 followed by …`.
                _ if i + 1 < parts.len() && runs_on(p) => format!("({})", term(p)),
                _ => term(p),
            })
            .collect::<Vec<_>>()
            .join(" followed by "),
        Term::Named { naming, text } => format!(
            "the {} of {}",
            match naming {
                Naming::SnakeCase => "snake case",
                Naming::KebabCase => "kebab case",
                Naming::CamelCase => "camel case",
                Naming::ConstantCase => "constant case",
                Naming::Words => "words",
                Naming::Plural => "plural",
                Naming::Article => "article",
                Naming::CapitalArticle => "capital article",
            },
            primary(text)
        ),
        Term::Cases {
            values,
            conditions,
            other,
        } => {
            let cases: Vec<String> = values
                .iter()
                .zip(conditions)
                .map(|(v, c)| {
                    if condition_open(c) {
                        format!("{} if ({})", term(v), condition_text(c))
                    } else {
                        format!("{} if {}", term(v), condition_text(c))
                    }
                })
                .collect();
            format!("({}, otherwise {})", cases.join(", "), term(other))
        }
        other => format!("whether {}", condition_text(other)),
    }
}

/// A text in quotes, a backslash or a quote within escaped.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Whether a value ends with a condition or an order (`… such that …`,
/// `… sorted by …`), which would take the words after it as its own.
fn runs_on(t: &Term) -> bool {
    match t {
        Term::Each { condition, key, .. } => condition.is_some() || key.is_some(),
        Term::Make { sources, .. } => sources.last().is_some_and(runs_on),
        // Its last field would seem to take the next words: `and big true
        // followed by …`.
        Term::Instance { .. } => true,
        _ => false,
    }
}

/// Whether a value as `primary` prints it ends with a `from` list (`a Y
/// from the z`), which goes on at a comma.
fn open(t: &Term) -> bool {
    let after_operand = |x: &Term| {
        !matches!(
            x,
            Term::ForEach { .. } | Term::Join { .. } | Term::Difference { .. }
        ) && !matches!(x, Term::Each { condition, key, .. } if condition.is_some() || key.is_some())
            && open(x)
    };
    let after_primary =
        |x: &Term| !matches!(x, Term::Join { .. } | Term::Difference { .. }) && open(x);
    match t {
        Term::Make { .. } => true,
        Term::Nav { object: x, .. }
        | Term::First { list: x }
        | Term::Last { list: x }
        | Term::Concatenation { list: x }
        | Term::Count { list: x }
        | Term::Before { item: x, .. }
        | Term::Decimal { decimals: x, .. }
        | Term::Opposite { part: x } => after_operand(x),
        Term::ForEach { body: x, .. }
        | Term::Lookup { ids: x, .. }
        | Term::Named { text: x, .. } => after_primary(x),
        Term::Each { key: Some(k), .. } => after_primary(k),
        Term::Each {
            condition: Some(c), ..
        } => condition_open(c),
        Term::Each { list, .. } => after_primary(list),
        Term::Instance { values, .. } => values.last().is_some_and(|v| {
            matches!(
                v,
                Term::Var { .. }
                    | Term::Nav { .. }
                    | Term::Named { .. }
                    | Term::First { .. }
                    | Term::Last { .. }
                    | Term::Count { .. }
            ) && open(v)
        }),
        _ => false,
    }
}

/// Whether a condition as `condition_text` prints it ends with a `from`
/// list.
fn condition_open(t: &Term) -> bool {
    match t {
        Term::All { parts } | Term::Any { parts } => parts.last().is_some_and(|c| {
            !matches!(c, Term::All { .. } | Term::Any { .. }) && condition_open(c)
        }),
        Term::Compare { rhs, .. } => open(rhs),
        Term::IsA { .. } | Term::Has { .. } | Term::Negation { .. } => false,
        Term::Exists {
            list, condition, ..
        } => match **condition {
            Term::TruthTerm { value: true } => open(list),
            Term::All { .. } | Term::Any { .. } => false,
            _ => condition_open(condition),
        },
        other => open(other),
    }
}

/// A value before a comma: in parentheses when it ends with a `from` list.
fn closed(t: &Term) -> String {
    if open(t) {
        format!("({})", term(t))
    } else {
        primary(t)
    }
}

/// A value that more words follow: also a list chosen by a condition or
/// put in order, whose condition would otherwise seem to run on.
fn operand(t: &Term) -> String {
    match t {
        Term::Each { condition, key, .. } if condition.is_some() || key.is_some() => {
            format!("({})", term(t))
        }
        Term::ForEach { .. } => format!("({})", term(t)),
        _ => primary(t),
    }
}

/// The value of a field of an instance: in parentheses unless it is a single
/// word, a text, a number or `the …`, which end where the next field
/// begins.
fn setting(t: &Term) -> String {
    match t {
        Term::Var { .. }
        | Term::Nav { .. }
        | Term::Named { .. }
        | Term::First { .. }
        | Term::Last { .. }
        | Term::Count { .. }
        | Term::IntTerm { .. }
        | Term::TruthTerm { .. }
        | Term::Nothing => term(t),
        Term::TextTerm { value } if value != "\n" && value != "\n\n" => term(t),
        _ => format!("({})", term(t)),
    }
}

/// A value where a single value is read: a join in parentheses.
fn primary(t: &Term) -> String {
    match t {
        Term::Join { .. } | Term::Difference { .. } => format!("({})", term(t)),
        _ => term(t),
    }
}

/// `, the key,` of a labelled mapping or make.
fn label_text(label: &Option<String>) -> String {
    label
        .as_ref()
        .map_or(String::new(), |l| format!(", the {},", words(l)))
}

fn condition_text(t: &Term) -> String {
    // A part of `and` or `or` in parentheses when it is one itself, or a
    // `there is … such that` whose condition, which reaches as far right as
    // it can, would take the parts after it or join them with the other
    // word.
    let clause = |c: &Term, last: bool, all: bool| match c {
        Term::All { .. } | Term::Any { .. } => format!("({})", condition_text(c)),
        Term::Exists { condition, .. }
            if !matches!(**condition, Term::TruthTerm { value: true })
                && (!last
                    || match **condition {
                        Term::All { .. } => !all,
                        Term::Any { .. } => all,
                        _ => false,
                    }) =>
        {
            format!("({})", condition_text(c))
        }
        _ => condition_text(c),
    };
    let joined = |parts: &[Term], all: bool| {
        parts
            .iter()
            .enumerate()
            .map(|(k, c)| clause(c, k + 1 == parts.len(), all))
            .collect::<Vec<_>>()
            .join(if all { " and " } else { " or " })
    };
    match t {
        Term::All { parts } => joined(parts, true),
        Term::Any { parts } => joined(parts, false),
        Term::Negation { part } => format!("not ({})", condition_text(part)),
        Term::Has {
            object,
            name,
            present,
        } => format!(
            "{} has {} {}",
            term(object),
            if *present {
                article_lower(&words(name))
            } else {
                "no"
            },
            words(name)
        ),
        Term::Compare { lhs, relation, rhs } => format!(
            "{} is {} {}",
            term(lhs),
            match relation {
                Relation::Equal => "equal to",
                Relation::NotEqual => "not equal to",
                Relation::Less => "less than",
                Relation::Greater => "greater than",
                Relation::AtLeast => "at least",
                Relation::AtMost => "at most",
            },
            term(rhs)
        ),
        Term::IsA { object, class } => {
            format!("{} is {} {class}", term(object), article(class))
        }
        Term::Exists {
            variable,
            class,
            list,
            condition,
        } => {
            // A condition of several parts in parentheses: how far `such
            // that` reaches is then plain to read.
            let such = match **condition {
                Term::All { .. } | Term::Any { .. } => format!("({})", condition_text(condition)),
                _ => condition_text(condition),
            };
            match class {
                Some(c) if matches!(**condition, Term::TruthTerm { value: true }) => {
                    format!("there is {} {c} within {}", article(c), term(list))
                }
                Some(c) => format!(
                    "there is {} {c} within {} such that {such}",
                    article(c),
                    term(list),
                ),
                None => format!(
                    "there is {} {} of {} such that {such}",
                    article_lower(&words(variable)),
                    words(variable),
                    term(list),
                ),
            }
        }
        other => term(other),
    }
}

fn article_lower(w: &str) -> &'static str {
    crate::tuml::print::article(w, false)
}
