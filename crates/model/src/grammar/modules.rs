//! The grammars as modules: each part of the language is a module of rules,
//! in a file of its own, joined to the others at rules it names (step 57).
//!
//! A module says which rules of other modules it refers to, its `uses`: these
//! are its joins, and the only places where a change to one module can change
//! how another reads. [`joins`] checks them against the rules (`qed grammar
//! NAME --check` reports it): a reference to another module's rule that is
//! not among the uses, a use that no module defines and a rule two modules
//! define are errors. A use not referred to is [`unused`]: none in the
//! general grammars but for the uses of a patch's operations that only a
//! model's names bring.

use super::*;

mod patch;
mod target;

/// qed's language as grammar models (step 56): one EBNF file per module in
/// `model/grammar/qed/`, its joins written `? uses … ?` before its first
/// rule. Two parts come from Rust tables, so that each has one source:
/// `? accepted phrases ?` (the phrases read as a canonical comparison,
/// [`crate::tuml::fix::TOLERATED`]) and `? time units ?` (the units of a
/// duration, [`crate::tuml::names::UNITS`]). The modules that depend on a
/// model's names (a patch's) or on the target metamodel stay in Rust.
const FILES: [(&str, &str); 13] = [
    (
        "model",
        include_str!("../../../../model/grammar/qed/model.ebnf"),
    ),
    (
        "declarations",
        include_str!("../../../../model/grammar/qed/declarations.ebnf"),
    ),
    (
        "classes",
        include_str!("../../../../model/grammar/qed/classes.ebnf"),
    ),
    (
        "types",
        include_str!("../../../../model/grammar/qed/types.ebnf"),
    ),
    (
        "instances",
        include_str!("../../../../model/grammar/qed/instances.ebnf"),
    ),
    (
        "machines",
        include_str!("../../../../model/grammar/qed/machines.ebnf"),
    ),
    (
        "examples",
        include_str!("../../../../model/grammar/qed/examples.ebnf"),
    ),
    (
        "scenarios",
        include_str!("../../../../model/grammar/qed/scenarios.ebnf"),
    ),
    (
        "associations",
        include_str!("../../../../model/grammar/qed/associations.ebnf"),
    ),
    (
        "conditions",
        include_str!("../../../../model/grammar/qed/conditions.ebnf"),
    ),
    (
        "values",
        include_str!("../../../../model/grammar/qed/values.ebnf"),
    ),
    (
        "formulas",
        include_str!("../../../../model/grammar/qed/formulas.ebnf"),
    ),
    (
        "transformation",
        include_str!("../../../../model/grammar/qed/transformation.ebnf"),
    ),
];

/// The text of a module with its computed parts written out.
fn expanded(text: &str) -> String {
    let accepted = crate::tuml::fix::TOLERATED
        .iter()
        .filter(|(_, _, accepted)| *accepted)
        .map(|(written, _, _)| {
            written
                .split_whitespace()
                .map(quote)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join(" | ");
    let units = crate::tuml::names::UNITS
        .iter()
        .flat_map(|(one, many, _)| [quote(one), quote(many)])
        .collect::<Vec<_>>()
        .join(" | ");
    text.replace("? accepted phrases ?", &accepted)
        .replace("? time units ?", &format!("( {units} )"))
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

/// A term of a module as a grammar expression.
fn expression(t: &crate::grammars::Term) -> G {
    use crate::grammars::Term;
    match t {
        Term::Literal { text } => G::Lit(text.clone()),
        Term::Lexeme { class } => G::Ref(leak(class)),
        Term::RuleRef { rule } => G::Ref(leak(rule)),
        Term::Sequence { items } => G::Seq(items.iter().map(expression).collect()),
        Term::Alternatives { options } => G::Alt(options.iter().map(expression).collect()),
        Term::Optional { term } => G::Opt(Box::new(expression(term))),
        Term::Repetition { term } => G::Star(Box::new(expression(term))),
        other => panic!("qed's grammar modules have no printing marks: {other:?}"),
    }
}

/// The module of a file of `model/grammar/qed/`.
fn read(name: &'static str, text: &str) -> Module {
    let g = printing::parse_ebnf(name, &expanded(text))
        .unwrap_or_else(|e| panic!("model/grammar/qed/{name}.ebnf: {e}"));
    let uses: Vec<&'static str> = g.uses.iter().map(|u| leak(u)).collect();
    Module {
        name,
        uses: Box::leak(uses.into_boxed_slice()),
        rules: g
            .rules
            .iter()
            .map(|r| (leak(&r.name), expression(&r.body)))
            .collect(),
    }
}

/// A module of qed's language read from its grammar model, once.
fn file(name: &str) -> Module {
    static READ: std::sync::OnceLock<Vec<Module>> = std::sync::OnceLock::new();
    READ.get_or_init(|| FILES.iter().map(|(n, t)| read(n, t)).collect())
        .iter()
        .find(|m| m.name == name)
        .unwrap_or_else(|| panic!("no grammar module {name}"))
        .clone()
}

/// Rules for one part of the language.
#[derive(Debug, Clone)]
pub struct Module {
    pub name: &'static str,
    /// The rules of other modules this one refers to: where it is joined.
    pub uses: &'static [&'static str],
    /// Its rules, in order.
    pub rules: Vec<(&'static str, G)>,
}

/// The modules of a grammar, in the order of its rules (the first rule of
/// the first module is the start symbol).
pub fn modules(start: Start, vocabulary: Option<&Model>) -> Vec<Module> {
    let shared = || {
        [
            "declarations",
            "classes",
            "types",
            "instances",
            "machines",
            "scenarios",
            "examples",
            "associations",
            "conditions",
            "values",
            "formulas",
        ]
        .map(file)
        .to_vec()
    };
    match start {
        Start::Model => [vec![file("model")], shared()].concat(),
        Start::Patch => [
            vec![patch::module(vocabulary)],
            shared(),
            vec![patch::operations(vocabulary)],
        ]
        .concat(),
        Start::Target => vec![target::module()],
        Start::Transformation => vec![file("transformation")],
    }
}

/// The rules a grammar expression refers to, in order, each once.
fn refers(g: &G, out: &mut Vec<&'static str>) {
    match g {
        G::Lit(_) => {}
        G::Ref(n) => {
            if !out.contains(n) {
                out.push(n);
            }
        }
        G::Seq(v) | G::Alt(v) => v.iter().for_each(|x| refers(x, out)),
        G::Opt(x) | G::Star(x) => refers(x, out),
    }
}

/// The rules of other modules a module refers to: what its `uses` must say.
pub fn joined(module: &Module) -> Vec<&'static str> {
    let own: Vec<&str> = module.rules.iter().map(|(n, _)| *n).collect();
    let mut out = Vec::new();
    for (_, g) in &module.rules {
        refers(g, &mut out);
    }
    out.retain(|n| !own.contains(n) && !TERMINALS.contains(n));
    out
}

/// The uses a module names but does not refer to.
pub fn unused(module: &Module) -> Vec<&'static str> {
    let joined = joined(module);
    module
        .uses
        .iter()
        .copied()
        .filter(|n| !joined.contains(n))
        .collect()
}

/// What is wrong with the way the modules are joined; empty when nothing.
pub fn joins(modules: &[Module]) -> Vec<String> {
    let mut errors = Vec::new();
    let mut defined: Vec<(&str, &str)> = Vec::new();
    for m in modules {
        for (n, _) in &m.rules {
            match defined.iter().find(|(r, _)| r == n) {
                Some((_, other)) if *other != m.name => {
                    errors.push(format!(
                        "{n} is defined by two modules, {other} and {}",
                        m.name
                    ));
                }
                Some(_) => {}
                None => defined.push((n, m.name)),
            }
        }
    }
    for m in modules {
        let joined = joined(m);
        for n in &joined {
            if !m.uses.contains(n) {
                errors.push(format!(
                    "module {} refers to {n}, which it does not define and does not name among its uses",
                    m.name
                ));
            }
        }
        for n in m.uses {
            if m.rules.iter().any(|(r, _)| r == n) {
                errors.push(format!(
                    "module {} names its own rule {n} among its uses",
                    m.name
                ));
            } else if !defined.iter().any(|(r, _)| r == n) {
                errors.push(format!(
                    "module {} uses {n}, which no module of the grammar defines",
                    m.name
                ));
            }
        }
    }
    errors
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shop() -> Model {
        crate::tuml::parse(include_str!("../../../../model/domain/shop.tuml")).unwrap()
    }

    #[test]
    fn every_grammar_s_modules_are_joined_where_they_say() {
        let m = shop();
        for start in [
            Start::Model,
            Start::Patch,
            Start::Target,
            Start::Transformation,
        ] {
            for vocabulary in [None, Some(&m)] {
                let modules = modules(start, vocabulary);
                let errors = joins(&modules);
                assert!(errors.is_empty(), "{start:?}: {errors:#?}");
                if vocabulary.is_none() {
                    for module in &modules {
                        let unused = unused(module);
                        let expected: &[&str] = if module.name == "operations" {
                            patch::WITH_VOCABULARY
                        } else {
                            &[]
                        };
                        assert_eq!(unused, expected, "{start:?}, module {}", module.name);
                    }
                }
            }
        }
    }

    /// What a model's names bring depends on the model (a model without
    /// requirements brings no `requirement_rest`): every rule the
    /// vocabulary's rules can name is among the operations' uses.
    #[test]
    fn every_rule_a_vocabulary_can_name_is_a_use() {
        let text = include_str!("vocabulary.rs");
        let operations = patch::operations(None);
        let own = patch::operations(None).rules;
        for piece in text.split("r(\"").skip(1) {
            let name = &piece[..piece.find('"').unwrap()];
            if !own.iter().any(|(n, _)| *n == name) && !TERMINALS.contains(&name) {
                assert!(operations.uses.contains(&name), "{name} is not a use");
            }
        }
    }

    /// The functions of `formulas.ebnf` are those the lexer reads with
    /// their `(` (`tuml::lexer::FUNCTIONS`): the grammar model states them,
    /// the lexer must agree.
    #[test]
    fn the_formula_functions_are_the_lexers() {
        fn literals(g: &G, out: &mut Vec<String>) {
            match g {
                G::Lit(s) if s.ends_with('(') && s.len() > 1 => out.push(s.clone()),
                G::Lit(_) | G::Ref(_) => {}
                G::Seq(v) | G::Alt(v) => v.iter().for_each(|x| literals(x, out)),
                G::Opt(x) | G::Star(x) => literals(x, out),
            }
        }
        let mut found = Vec::new();
        for (_, g) in &file("formulas").rules {
            literals(g, &mut found);
        }
        found.sort();
        let mut lexer: Vec<String> = crate::tuml::lexer::FUNCTIONS
            .iter()
            .map(|f| format!("{f}("))
            .collect();
        lexer.sort();
        assert_eq!(found, lexer);
    }

    /// Every module file reads, and names its joins.
    #[test]
    fn the_grammar_models_read() {
        for (name, _) in FILES {
            assert!(!file(name).rules.is_empty(), "{name}");
        }
        assert!(file("values").uses.contains(&"formula"));
    }

    #[test]
    fn an_undeclared_join_is_found() {
        let mut modules = modules(Start::Model, None);
        let values = modules.iter_mut().find(|m| m.name == "values").unwrap();
        values.rules.push(("formula", r("class")));
        let errors = joins(&modules);
        assert!(
            errors
                .iter()
                .any(|e| e.contains("module values refers to class")),
            "{errors:?}"
        );
    }
}
