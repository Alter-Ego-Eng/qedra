//! What the compiler of the model's reader asks of terms and decisions.

use qed_cartridge_api::rust::{ident as rust_ident, snake};
use qed_model::grammar::reading::Decision;
use qed_model::grammars::Term;
use qed_model::tuml::syntax::model_words::NO_VALUE;

/// The parts of the objects of a class: a field for each attribute read,
/// with its Rust type, and the kinds chosen by `#Kind`.
#[derive(Default)]
pub(super) struct Parts {
    pub(super) fields: Vec<(String, String)>,
    pub(super) kinds: Vec<String>,
}

/// What the alternatives of a decision are.
pub(super) enum Mode {
    /// Parts of the object being read.
    Fill,
    /// Kinds, each read by its rule, which gives the value of the decision.
    Kinds,
    /// What is left of kinds whose first words were read into the parts of
    /// the last one, in the fields named.
    Shared {
        rules: Vec<String>,
        fields: Vec<String>,
    },
}

/// `TUML_UPPER`, `attribute_type` as the name of a type: `TumlUpper`,
/// `AttributeType`.
pub(super) fn alias(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let w = w.to_lowercase();
            w[..1].to_uppercase() + &w[1..]
        })
        .collect()
}

pub(super) fn field(attribute: &str) -> String {
    rust_ident(&snake(attribute))
}

/// The fields `t` keeps a value in.
pub(super) fn kept(t: &Term, out: &mut Vec<String>) {
    match t {
        Term::Assignment { term, .. } if matches!(&**term, Term::Lexeme { class } if NO_VALUE.contains(&class.as_str())) =>
            {}
        Term::Assignment { attribute, .. } => {
            let f = field(attribute);
            if !out.contains(&f) {
                out.push(f);
            }
        }
        t => t.children().into_iter().for_each(|x| kept(x, out)),
    }
}

/// The last alternative a decision takes.
pub(super) fn taken(d: &Decision) -> Option<usize> {
    match d {
        Decision::Take(i) => Some(*i),
        Decision::Test { tests, default, .. } => tests
            .iter()
            .filter_map(|t| taken(&t.1))
            .chain(*default)
            .max(),
        Decision::Shared { rests, .. } => rests.iter().map(|r| r.0).max(),
    }
}

/// The rules read into an object after what kinds share.
pub(super) fn left_of_shared(d: &Decision, out: &mut Vec<String>) {
    match d {
        Decision::Take(_) => {}
        Decision::Test { tests, .. } => tests.iter().for_each(|t| left_of_shared(&t.1, out)),
        Decision::Shared { rests, .. } => {
            for t in rests.iter().flat_map(|r| &r.1) {
                if let Term::RuleRef { rule } = t
                    && !out.contains(rule)
                {
                    out.push(rule.clone());
                }
            }
        }
    }
}

/// The rules `t` reads an attribute's value with.
pub(super) fn assigned<'t>(t: &'t Term, out: &mut Vec<&'t str>) {
    match t {
        Term::Assignment { term, .. } => {
            if let Term::RuleRef { rule } = &**term {
                out.push(rule);
            }
        }
        t => t.children().into_iter().for_each(|x| assigned(x, out)),
    }
}
