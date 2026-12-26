//! Texts without a maximum, on targets that take them from outside: a
//! warning, since nothing in the model says how much a caller may send
//! (step 58d). A metamodel or a firmware takes none, so only a profile asks.

use qed_model::ir::{Diagnostic, Model, PrimType, Severity, TypeRef};
use qed_model::kinds;
use qed_model::tuml::names::words;

pub const RULE: &str = "Gen.TextMaximum";

/// The cartridges whose code takes texts from callers.
const TAKES: &[&str] = &[
    "rust-axum",
    "python-mcp",
    "python-firestore",
    "python-types",
    "typescript-types",
];

pub fn warnings(model: &Model, cartridges: &[String]) -> Vec<Diagnostic> {
    if !cartridges.iter().any(|c| TAKES.contains(&c.as_str())) {
        return Vec::new();
    }
    let mut out: Vec<Diagnostic> = Vec::new();
    let mut warn = |element: &str, name: &str, what: String| {
        // Its name may point to a kind of text: said, never applied (step
        // 59b), since a `name` may be a ship's.
        let hint = match kind_of(model, name) {
            Some(kind) => format!(
                "write \"{kind}\" if it is one, or the most it needs, such as \"text of at most 200 characters\""
            ),
            None => "write the most it needs, such as \"text of at most 200 characters\"".into(),
        };
        let d = Diagnostic {
            element: element.to_string(),
            rule: RULE.into(),
            severity: Severity::Warning,
            message: format!(
                "{what} has no maximum length: a caller may send a text as large as a request"
            ),
            hint: Some(hint),
        };
        // An event names its parameters on each of its transitions.
        if !out.iter().any(|o| o.message == d.message) {
            out.push(d);
        }
    };
    for c in &model.classes {
        for a in &c.attrs {
            if a.length.is_none() && a.format.is_none() && !a.creator && is_text(&a.r#type) {
                warn(
                    &a.id,
                    &a.name,
                    format!("the {} of {}", words(&a.name), c.name),
                );
            }
        }
        let machines = c.statemachine.iter();
        for t in machines.flat_map(|m| &m.transitions) {
            for p in &t.event.params {
                if p.length.is_none() && p.format.is_none() && is_text(&p.r#type) {
                    let event = words(&t.event.name);
                    warn(
                        &t.id,
                        &p.name,
                        format!("the {} of the event {event} of {}", words(&p.name), c.name),
                    );
                }
            }
        }
    }
    let queries = model
        .queries
        .iter()
        .map(|q| ("query", &q.id, &q.name, &q.params));
    let operations = model.operations.iter();
    let operations = operations.map(|o| ("operation", &o.id, &o.name, &o.params));
    for (kind, id, name, params) in queries.chain(operations) {
        for p in params {
            if p.length.is_none() && p.format.is_none() && is_text(&p.r#type) {
                warn(
                    id,
                    &p.name,
                    format!("the {} of the {kind} {}", words(&p.name), words(name)),
                );
            }
        }
    }
    out
}

/// The kind of text the words of a name point to: its last words are a name
/// of the kind (`office email`), one the model declares or one of qed's.
fn kind_of(model: &Model, name: &str) -> Option<String> {
    let said = words(name);
    let shipped = kinds::shipped().iter();
    let others = shipped.filter(|k| !model.formats.iter().any(|f| f.id == k.id));
    model
        .formats
        .iter()
        .chain(others)
        .find(|k| {
            std::iter::once(&k.name).chain(&k.synonyms).any(|n| {
                let n = kinds::words(n);
                said == n || said.ends_with(&format!(" {n}"))
            })
        })
        .map(|k| kinds::words(&k.name))
}

fn is_text(t: &TypeRef) -> bool {
    matches!(
        t,
        TypeRef::PrimTypeRef {
            prim: PrimType::String
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "Model M, version 1.\n\nA Box has:\n  - code: text of at most 9 characters\n  - note: optional text\n  - size: integer from 0 to 9, initially 0\n\nState machine Life for a Box:\n  - states: Open (initial), Shut\n  - on close with why (text), Open becomes Shut\n  - on close with why (text), Shut becomes Shut\n\nQuery named with wanted (text):\n  each Box such that the code is equal to the wanted.\n";

    #[test]
    fn each_text_a_caller_sends_is_warned_of_once() {
        let model = qed_model::tuml::parse(MODEL).unwrap();
        let service = ["sql-postgres".to_string(), "rust-axum".to_string()];
        let found = warnings(&model, &service);
        let what: Vec<&str> = found
            .iter()
            .map(|d| d.message.split(" has no maximum").next().unwrap())
            .collect();
        assert_eq!(
            what,
            [
                "the note of Box",
                "the why of the event close of Box",
                "the wanted of the query named"
            ]
        );
        assert!(found.iter().all(|d| d.severity == Severity::Warning));
        assert!(!found[0].hint.as_ref().unwrap().contains("if it is one"));
        // A target that takes no text asks nothing.
        assert!(warnings(&model, &["c-embedded".to_string()]).is_empty());
    }

    #[test]
    fn a_name_that_points_to_a_kind_is_told_so() {
        let model = qed_model::tuml::parse(
            "Model M, version 1.\n\nA TaxCode is text of exactly 16 characters.\n\nA Box has:\n  - name: text\n  - office email: text\n  - tax code: text\n  - phone number: text\n",
        )
        .unwrap();
        let hints: Vec<String> = warnings(&model, &["rust-axum".to_string()])
            .into_iter()
            .map(|d| d.hint.unwrap())
            .collect();
        let kind = |h: &String| {
            h.strip_prefix("write \"")
                .and_then(|h| h.split_once("\" if it is one"))
                .map(|k| k.0.to_string())
        };
        let kinds: Vec<Option<String>> = hints.iter().map(kind).collect();
        let kinds: Vec<Option<&str>> = kinds.iter().map(Option::as_deref).collect();
        assert_eq!(
            kinds,
            [
                None,
                Some("email address"),
                Some("tax code"),
                Some("phone number")
            ]
        );
    }
}
