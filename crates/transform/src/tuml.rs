//! qed's own language printed by a transformation and a printing grammar
//! (step 56a): the model is made into the sentences of
//! `model/self/sentences.tuml` by `model/transformations/tuml.tuml`, and
//! the sentences printed by `model/grammar/tuml.print.ebnf`. It prints the
//! head of a model and its enumerations, equal to the canonical printer
//! (`qed_model::tuml::print`) on every model of the repository; the other
//! declarations follow, one kind at a time, until it prints them all.

use std::sync::LazyLock;

use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammar::unparse;
use qed_model::grammars::PrintingGrammar;
use qed_model::ir::Model;
use qed_model::metamodels;
use qed_model::sentences::Document;
use qed_model::transformation::Transformation;
use qed_model::tuml::{Detail, summary};
use serde_json::Value;

static TRANSFORMATION: LazyLock<Transformation> = LazyLock::new(|| {
    qed_model::tuml::transformation::parse(include_str!("../../../model/transformations/tuml.tuml"))
        .unwrap_or_else(|e| panic!("model/transformations/tuml.tuml: {e}"))
});

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "tuml.print",
        include_str!("../../../model/grammar/tuml.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/tuml.print.ebnf: {e}"))
});

/// The sentences of `model`, as `model/self/sentences.tuml` types them.
pub fn sentences(model: &Model) -> Result<Document, String> {
    let out = sentences_of(serde_json::to_value(model).map_err(|e| e.to_string())?)?;
    serde_json::from_value(out).map_err(|e| e.to_string())
}

/// The sentences as JSON, which the printing grammar reads as they are.
fn sentences_of(input: Value) -> Result<Value, String> {
    crate::run(
        &TRANSFORMATION,
        &[metamodels::qed()],
        metamodels::sentences(),
        &[input],
    )
}

/// `model` as qed's language prints it, its descriptions in full: the
/// canonical form.
pub fn print(model: &Model) -> Result<String, String> {
    print_with(model, Detail::Full)
}

/// `model` with its descriptions in full, as a summary (the first
/// sentence of each), or not at all; below full, an operation is its
/// contract, without its cases. The model is cut down so before it is
/// printed: every description, at any depth, and the cases of its
/// operations.
pub fn print_with(model: &Model, detail: Detail) -> Result<String, String> {
    unparse::print(&GRAMMAR, "document", &sentences_of(cut(model, detail)?)?)
}

/// The sentences of `model` at a level of detail.
pub fn sentences_with(model: &Model, detail: Detail) -> Result<Document, String> {
    serde_json::from_value(sentences_of(cut(model, detail)?)?).map_err(|e| e.to_string())
}

/// `model` as JSON, cut down to a level of detail.
fn cut(model: &Model, detail: Detail) -> Result<Value, String> {
    let mut input = serde_json::to_value(model).map_err(|e| e.to_string())?;
    if detail != Detail::Full {
        descriptions(&mut input, detail);
        if let Some(Value::Array(operations)) = input.get_mut("operations") {
            for o in operations {
                o["cases"] = Value::Array(Vec::new());
            }
        }
    }
    Ok(input)
}

/// Every description in `v` summarised, or removed for the structure.
fn descriptions(v: &mut Value, detail: Detail) {
    match v {
        Value::Object(fields) => {
            for (k, x) in fields.iter_mut() {
                match x {
                    Value::String(text) if k == "description" => {
                        *x = match detail {
                            Detail::Summary => Value::String(summary(text)),
                            _ => Value::Null,
                        };
                    }
                    _ => descriptions(x, detail),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|x| descriptions(x, detail)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use qed_model::grammar::mapping;
    use qed_model::tuml::workspace;

    use super::*;

    const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

    /// Every model of the repository, with the models it uses.
    fn models() -> Vec<(PathBuf, Model)> {
        let mut files = Vec::new();
        for dir in ["model/domain", "model/self", "model/units", "model/lexicon"] {
            let mut found: Vec<PathBuf> = std::fs::read_dir(Path::new(ROOT).join(dir))
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
                .collect();
            found.sort();
            files.extend(found);
        }
        files
            .into_iter()
            .filter_map(|f| {
                let text = std::fs::read_to_string(&f).unwrap();
                text.starts_with("Model ").then(|| {
                    let used = workspace::used_models_of(&f, text.clone()).unwrap();
                    let m = qed_model::tuml::parse_with(&text, &used)
                        .unwrap_or_else(|e| panic!("{}: {e}", f.display()));
                    (f, m)
                })
            })
            .collect()
    }

    /// The models of the documentation: each ```tuml block that is a
    /// whole model.
    fn documented() -> Vec<(PathBuf, Model)> {
        let mut out = Vec::new();
        let mut files = vec![Path::new(ROOT).join("README.md")];
        let mut dirs = vec![Path::new(ROOT).join("docs")];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "md") {
                    files.push(p);
                }
            }
        }
        files.sort();
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            for block in text.split("```tuml\n").skip(1) {
                let block = block.split("```").next().unwrap_or_default();
                if block.starts_with("Model ")
                    && let Ok(m) = qed_model::tuml::parse(block)
                {
                    out.push((f.clone(), m));
                }
            }
        }
        out
    }

    #[test]
    fn the_printer_from_the_grammar_is_the_canonical_printer() {
        let mut models = models();
        assert!(models.len() > 30, "{} models", models.len());
        let documented = documented();
        assert!(documented.len() > 20, "{} documented", documented.len());
        models.extend(documented);
        let (mut enums, mut attributes, mut values, mut written) = (0, 0, 0, 0);
        let (mut machines, mut all_machines, mut operations, mut all_operations) = (0, 0, 0, 0);
        let mut others = [0; 4];
        for (file, m) in &models {
            let part = m.clone();
            machines += part
                .classes
                .iter()
                .filter(|c| c.statemachine.is_some())
                .count();
            all_machines += m
                .classes
                .iter()
                .filter(|c| c.statemachine.is_some())
                .count();
            operations += part.operations.len();
            others[0] += part.queries.len();
            others[1] += part.requirements.len();
            others[2] += part.preferences.len();
            others[3] += part.instances.len();
            all_operations += m.operations.len();
            written += m
                .classes
                .iter()
                .map(|c| {
                    c.attrs.iter().filter(|a| a.initial.is_some()).count()
                        + c.derived.len()
                        + c.invariants.len()
                })
                .sum::<usize>();
            enums += part.enums.len();
            attributes += part.classes.iter().map(|c| c.attrs.len()).sum::<usize>();
            values += part
                .classes
                .iter()
                .map(|c| {
                    c.attrs.iter().filter(|a| a.initial.is_some()).count()
                        + c.derived.len()
                        + c.invariants.len()
                })
                .sum::<usize>();
            for detail in [Detail::Full, Detail::Summary, Detail::Structure] {
                let expected = qed_model::tuml::print_with(&part, detail).unwrap();
                let got = print_with(&part, detail)
                    .unwrap_or_else(|e| panic!("{} ({detail:?}): {e}", file.display()));
                assert_eq!(got, expected, "{} ({detail:?})", file.display());
                // The same transformation and grammar compiled to Rust
                // (generated/self/rust/sentences_of.rs, printer.rs).
                let interpreted = sentences_with(&part, detail).unwrap();
                let cut: Model = serde_json::from_value(cut(&part, detail).unwrap()).unwrap();
                let made = qed_model::sentences_of::run(&cut)
                    .unwrap_or_else(|e| panic!("{} ({detail:?}), compiled: {e}", file.display()));
                assert!(
                    made == interpreted,
                    "{} ({detail:?}): the compiled transformation makes other sentences",
                    file.display()
                );
                let compiled = qed_model::printer::print(&made);
                assert_eq!(
                    compiled.as_deref(),
                    Some(expected.as_str()),
                    "{} ({detail:?}), compiled",
                    file.display()
                );
            }
        }
        assert!(enums > 50, "{enums} enumerations");
        assert!(attributes > 500, "{attributes} attributes");
        eprintln!("{values} of {written} initial values, derived values and rules printed");
        eprintln!(
            "{machines} of {all_machines} state machines, {operations} of {all_operations} operations printed"
        );
        assert!(values > 250, "{values} of {written} values printed");
        let [queries, requirements, preferences, instances] = others;
        eprintln!(
            "{queries} queries, {requirements} requirements, {preferences} preferences, {instances} instances printed"
        );
        assert!(queries > 5 && requirements > 5 && preferences > 0 && instances > 5);
    }

    /// The forms no model of the repository has yet: libraries, other
    /// names of values, a described value of an enumeration of one line.
    /// Every part printed alone (a condition, a value, an attribute's type,
    /// an end, a transition's label, a query, an instance, the items of a
    /// requirement, and each element of the inventory) is written in the
    /// print of its model, on every model of the repository: the parts and
    /// the whole agree. Whitespace is compared as one space, and the model is
    /// printed without descriptions, so that a part's lines are together.
    #[test]
    fn parts_are_written_as_in_their_model() {
        use qed_model::tuml as t;
        let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut count = 0;
        for (file, m) in models() {
            let f = file.display();
            let mut v = serde_json::to_value(&m).unwrap();
            descriptions(&mut v, Detail::Structure);
            let m: Model = serde_json::from_value(v).unwrap();
            let whole = flat(&t::print(&m).unwrap_or_else(|e| panic!("{f}: {e}")));
            let mut found = |part: Result<String, t::PrintError>| {
                count += 1;
                let part = flat(&part.unwrap_or_else(|e| panic!("{f}: {e}")));
                assert!(whole.contains(&part), "{f}: {part:?} is not in the model");
            };
            for c in &m.classes {
                for i in &c.invariants {
                    found(t::condition_text(&i.expr));
                }
                for d in &c.derived {
                    found(t::value_text(&d.value));
                }
                for a in &c.attrs {
                    found(t::attribute_type(a));
                    if let Some(e) = &a.initial {
                        found(t::value_text(e));
                    }
                }
                if let Some(sm) = &c.statemachine {
                    for x in &sm.transitions {
                        if let Some(g) = &x.guard {
                            found(t::condition_text(g));
                        }
                        // The label is the line without `on` and the states.
                        let label = t::transition_label(x).unwrap();
                        let states = format!(
                            ", {} becomes {}",
                            x.source.rsplit('.').next().unwrap_or(&x.source),
                            x.target.rsplit('.').next().unwrap_or(&x.target)
                        );
                        // The event ends where the guard begins, or the
                        // effects, or what holds afterwards.
                        let end = if x.guard.is_some() {
                            label.find(" if ")
                        } else {
                            [", then", ", afterwards"]
                                .iter()
                                .filter_map(|w| label.find(w))
                                .min()
                        };
                        let (event, rest) = match end {
                            Some(k) => label.split_at(k),
                            _ => (label.as_str(), ""),
                        };
                        let event = if x.after.is_some() {
                            event.to_string()
                        } else {
                            format!("on {event}")
                        };
                        found(Ok(format!("{}{states}{rest}", event.trim_end())));
                    }
                }
            }
            for a in &m.associations {
                for e in &a.ends {
                    found(t::end_line(e));
                }
            }
            for q in &m.queries {
                found(t::query_text(q));
            }
            for i in &m.instances {
                found(t::instance_text(i));
            }
            for r in &m.requirements {
                for id in &r.satisfied_by {
                    found(t::trace_item(&m, r, id).map(|x| format!("- {x}")));
                }
                assert!(t::trace_item(&m, r, "no such element").is_err(), "{f}");
            }
            for e in t::elements(&m).unwrap_or_else(|e| panic!("{f}: {e}")) {
                if !matches!(
                    e.kind,
                    t::ElementKind::Enum | t::ElementKind::Association | t::ElementKind::Instance
                ) {
                    found(Ok(e.text));
                }
            }
        }
        assert!(count > 1000, "{count}");
    }

    #[test]
    fn every_form_of_a_head_and_an_enumeration_prints_as_the_canonical_printer() {
        let text = "Model Shop, version 3.\n\nA Mode is one of: Eco (also called Economy or Green), Normal (also called Standard).\n> How it runs.\n\nA Level is one of:\n  - Low (also called Weak)\n    > Barely.\n  - High\n";
        let base = qed_model::tuml::parse(text).unwrap();
        let names = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        for (uses, libraries) in [
            (vec![], vec![]),
            (vec!["A"], vec![]),
            (vec!["A", "B", "C"], vec![]),
            (vec![], vec!["Money"]),
            (vec![], vec!["Money", "Time", "Units"]),
            (vec!["A"], vec!["Money"]),
            (vec!["A", "B"], vec!["Money", "Time"]),
        ] {
            let mut m = base.clone();
            m.uses = names(&uses);
            m.libraries = names(&libraries);
            assert_eq!(
                print(&m).unwrap(),
                qed_model::tuml::print(&m).unwrap(),
                "{uses:?} {libraries:?}"
            );
        }
    }

    /// The forms of formulas, as the canonical printer's own tests write
    /// them, with words around and inside them.
    #[test]
    fn formulas_print_as_the_canonical_printer() {
        for value in [
            "the x · the y + 1",
            "the x × the y - 1",
            "(the x + the y)²",
            "(the x plus the y)^2",
            "−the x²",
            "the x^(1 / 2)",
            "the x⁻¹",
            "2^the x^the y",
            "(2^the x)^the y",
            "the x − (the y − 1)",
            "|the x - the y|",
            "⌊the x / 2⌋",
            "⌈the x / 2⌉ + 1",
            "sqrt(the x)",
            "abs(the x − the y)",
            "min(the x, the y, 3)",
            "max(the x, 1) · 2",
            "ln(the x) / exp(the y)",
            "the x · −2",
            "the x plus the y times 2",
            "the x plus (the y · 2)",
            "(the x · 2) plus 1",
            "the character 1 of the name",
            "the characters 2 to (the x plus 1) of the name",
        ] {
            let text = format!(
                "Model M, version 1.\n\nA Motor has:\n  - x: integer from 0 to 100, initially 0\n  - y: integer from 0 to 100, initially 0\n  - name: text\n\nThe c of a Motor is {value}.\n"
            );
            let m = qed_model::tuml::parse(&text).unwrap_or_else(|e| panic!("{value}: {e}"));
            assert_eq!(
                print(&m).unwrap_or_else(|e| panic!("{value}: {e}")),
                qed_model::tuml::print(&m).unwrap(),
                "{value}"
            );
        }
    }

    #[test]
    fn the_grammar_prints_every_sentence() {
        // Warnings name the operators of formulas, not printed yet.
        let findings = mapping::check(&GRAMMAR, metamodels::sentences());
        let errors: Vec<_> = findings.iter().filter(|f| f.error).collect();
        assert!(errors.is_empty(), "{errors:?}");
    }
}

/// Work to compare the printers by (instructions, not wall-clock time:
/// `valgrind --tool=callgrind` on `timing::compiled` and
/// `timing::generated`, both printing `qed.tuml` ten times).
#[cfg(test)]
mod timing {
    fn model() -> qed_model::ir::Model {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../model/self/qed.tuml");
        let f = std::path::Path::new(root);
        let text = std::fs::read_to_string(f).unwrap();
        let used = qed_model::tuml::workspace::used_models_of(f, text.clone()).unwrap();
        qed_model::tuml::parse_with(&text, &used).unwrap()
    }

    #[test]
    #[ignore]
    fn generated() {
        let m = model();
        for _ in 0..10 {
            super::print(&m).unwrap();
        }
    }

    #[test]
    #[ignore]
    fn grammar_interpreted() {
        let d = serde_json::to_value(super::sentences(&model()).unwrap()).unwrap();
        for _ in 0..10 {
            super::unparse::print(&super::GRAMMAR, "document", &d).unwrap();
        }
    }

    #[test]
    #[ignore]
    fn grammar_compiled() {
        let d = super::sentences(&model()).unwrap();
        for _ in 0..10 {
            qed_model::printer::print(&d).unwrap();
        }
    }

    #[test]
    #[ignore]
    fn compiled() {
        let m = model();
        for _ in 0..10 {
            qed_model::printer::print(&qed_model::sentences_of::run(&m).unwrap()).unwrap();
        }
    }
}
