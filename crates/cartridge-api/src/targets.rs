//! Target conventions, read from the target models in `model/targets/`
//! instead of being hard-coded in each cartridge: the type that stores an
//! integer, the words a language reserves, and the results of an event.
//!
//! The Lean target gate checks these models (`scripts/check-gate.sh`); in
//! particular `choose_sound` proves that the type `choose` returns holds
//! every value of the range, and `choose_total` that there is one for every
//! range within 32 bits. `choose` here is the same first-match rule.

use std::sync::LazyLock;

use qed_model::bounded::Range;
pub use qed_model::target::{Outcome, Status, Storage, StorageType, Target, ValueKind};
use qed_model::tuml::target::parse;

fn load(name: &str, text: &str) -> Target {
    parse(text).unwrap_or_else(|e| panic!("model/targets/{name}.tuml: {e}"))
}

static C: LazyLock<Target> =
    LazyLock::new(|| load("c", include_str!("../../../model/targets/c.tuml")));
static RUST: LazyLock<Target> =
    LazyLock::new(|| load("rust", include_str!("../../../model/targets/rust.tuml")));
static SYSTEMVERILOG: LazyLock<Target> = LazyLock::new(|| {
    load(
        "systemverilog",
        include_str!("../../../model/targets/systemverilog.tuml"),
    )
});
static LEAN: LazyLock<Target> =
    LazyLock::new(|| load("lean", include_str!("../../../model/targets/lean.tuml")));
static PYTHON: LazyLock<Target> =
    LazyLock::new(|| load("python", include_str!("../../../model/targets/python.tuml")));
static TYPESCRIPT: LazyLock<Target> = LazyLock::new(|| {
    load(
        "typescript",
        include_str!("../../../model/targets/typescript.tuml"),
    )
});
static WIT: LazyLock<Target> =
    LazyLock::new(|| load("wit", include_str!("../../../model/targets/wit.tuml")));

/// `model/targets/c.tuml`.
pub fn c() -> &'static Target {
    &C
}

/// `model/targets/rust.tuml`.
pub fn rust() -> &'static Target {
    &RUST
}

/// `model/targets/systemverilog.tuml`.
pub fn systemverilog() -> &'static Target {
    &SYSTEMVERILOG
}

/// `model/targets/wit.tuml`.
pub fn wit() -> &'static Target {
    &WIT
}

/// `model/targets/python.tuml`: a language with no storage types, whose
/// reserved words the `python-mcp` cartridge escapes.
pub fn python() -> &'static Target {
    &PYTHON
}

/// `model/targets/typescript.tuml`: the types of values the
/// `typescript-types` cartridge writes, and the names its fields escape.
pub fn typescript() -> &'static Target {
    &TYPESCRIPT
}

/// `model/targets/lean.tuml`.
pub fn lean() -> &'static Target {
    &LEAN
}

/// A target model by its file name: `c`, `rust`, `systemverilog`, `wit`,
/// `lean`.
pub fn by_name(name: &str) -> Option<&'static Target> {
    match name {
        "c" => Some(c()),
        "rust" => Some(rust()),
        "systemverilog" => Some(systemverilog()),
        "wit" => Some(wit()),
        "lean" => Some(lean()),
        _ => None,
    }
}

/// Every target model, for tests and documentation.
pub fn all() -> [&'static Target; 5] {
    [c(), rust(), systemverilog(), wit(), lean()]
}

/// The first type that holds a range (`TargetGate.choose`).
pub fn choose<'t>(target: &'t Target, r: &Range) -> Option<&'t StorageType> {
    target
        .types
        .iter()
        .find(|t| t.min <= r.min && r.max <= t.max)
}

/// Whether a word is reserved.
pub fn is_reserved(target: &Target, word: &str) -> bool {
    target.reserved.iter().any(|w| w == word)
}

/// A name as an identifier: escaped if it is a reserved word.
pub fn escape(target: &Target, name: &str) -> String {
    if is_reserved(target, name) {
        format!(
            "{}{name}{}",
            target.escape_prefix.as_deref().unwrap_or(""),
            target.escape_suffix.as_deref().unwrap_or("")
        )
    } else {
        name.to_string()
    }
}

/// The type of a kind of value, as the target writes it (`Values are
/// written:`). `held` is the type a form holds (`Option<{}>` gives
/// `Option<held>`); the target gate proves that such a spelling has one
/// `{}`, and the others none.
pub fn spell(target: &Target, kind: ValueKind, held: &str) -> String {
    target
        .values
        .iter()
        .find(|v| v.kind == kind)
        .unwrap_or_else(|| panic!("target {} does not spell {kind:?}", target.name))
        .spelling
        .replacen("{}", held, 1)
}

/// The status of an outcome. The target gate proves that the required ones
/// (out of range, not allowed, refused, rule broken) exist, once each.
pub fn status(target: &Target, outcome: Outcome) -> &Status {
    target
        .statuses
        .iter()
        .find(|s| s.meaning == outcome)
        .unwrap_or_else(|| panic!("target {} has no status for {outcome:?}", target.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_target_model_loads() {
        for t in all() {
            assert!(!t.reserved.is_empty(), "{}", t.name);
            if t.statuses.is_empty() {
                continue;
            }
            for o in [
                Outcome::OutOfRange,
                Outcome::NotAllowed,
                Outcome::Refused,
                Outcome::RuleBroken,
            ] {
                status(t, o);
            }
        }
    }

    #[test]
    fn first_type_that_holds_the_range() {
        let r = |min, max| Range { min, max };
        assert_eq!(choose(c(), &r(0, 255)).unwrap().name, "uint8_t");
        assert_eq!(choose(c(), &r(0, 70_000)).unwrap().name, "uint32_t");
        assert_eq!(choose(c(), &r(-1, 1)).unwrap().name, "int8_t");
        assert_eq!(choose(rust(), &r(0, 70_000)).unwrap().name, "i32");
        assert_eq!(choose(wit(), &r(-40, 125)).unwrap().name, "s8");
        assert!(choose(systemverilog(), &r(0, 1)).is_none());
        assert_eq!(escape(rust(), "type"), "r#type");
        assert_eq!(escape(c(), "int"), "int_");
        assert_eq!(escape(wit(), "flags"), "%flags");
        assert_eq!(escape(lean(), "class"), "«class»");
        assert_eq!(escape(python(), "lambda"), "lambda_");
    }
}
