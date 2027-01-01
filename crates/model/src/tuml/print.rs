//! What printing shares: its errors, its levels of detail, the elements
//! of a model, and the words it needs. The printing itself is made from
//! models ([`super::printed`], step 56a): the transformation
//! `model/transformations/tuml.tuml` and the printing grammar
//! `model/grammar/tuml.print.ebnf`, compiled to Rust by the self cartridge.

use std::fmt;

/// The IR holds something the language cannot spell (e.g. a multiplicity of 2..5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintError {
    pub element: String,
    pub message: String,
}

impl fmt::Display for PrintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.element, self.message)
    }
}

impl std::error::Error for PrintError {}

/// "a" or "an" before a name ([`crate::naming::article`]).
pub fn article(name: &str, capital: bool) -> &'static str {
    crate::naming::article(name, capital)
}

/// How much of each description to print.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    /// No descriptions: the structure only.
    Structure,
    /// The first sentence (or first line) of each description.
    Summary,
    /// Descriptions in full. This is the canonical form.
    Full,
}

/// The first sentence of a description, or its first line if shorter.
pub fn summary(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let line = line.trim_start_matches('#').trim();
    match line.find(". ") {
        Some(i) => line[..=i].to_string(),
        None => line.to_string(),
    }
}

/// What kind of model element an [`Element`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ElementKind {
    Model,
    Enum,
    /// A kind of text: `A RunId is text written as …`.
    TextFormat,
    Literal,
    Class,
    Attribute,
    /// A derived value: `The excess of a Pump is …`.
    Derived,
    Rule,
    StateMachine,
    State,
    /// What a state does when it is entered or left: `entering Running, set
    /// the motor to On`.
    Action,
    Transition,
    Association,
    End,
    Operation,
    Query,
    Requirement,
    Scenario,
    Examples,
    /// An element defined in code, known at the structure level.
    Code,
    /// An instance: `The House Courtyard has:`.
    Instance,
    /// A value or link written for an instance: `plot area: 300`.
    Slot,
    /// `Preference "south light" for a Room:`.
    Preference,
    /// `An Editor is an actor …`.
    Actor,
    /// `An Editor may change a Project of its team.`
    Right,
}

impl ElementKind {
    /// The element kind in plain words, e.g. `state machine`.
    pub fn words(self) -> &'static str {
        match self {
            ElementKind::Model => "model",
            ElementKind::Enum => "enumeration",
            ElementKind::TextFormat => "kind of text",
            ElementKind::Literal => "value",
            ElementKind::Class => "class",
            ElementKind::Attribute => "attribute",
            ElementKind::Derived => "derived value",
            ElementKind::Rule => "rule",
            ElementKind::StateMachine => "state machine",
            ElementKind::State => "state",
            ElementKind::Action => "action",
            ElementKind::Transition => "transition",
            ElementKind::Association => "association",
            ElementKind::End => "association end",
            ElementKind::Operation => "operation",
            ElementKind::Query => "query",
            ElementKind::Requirement => "requirement",
            ElementKind::Scenario => "scenario",
            ElementKind::Examples => "examples",
            ElementKind::Code => "element defined in code",
            ElementKind::Instance => "instance",
            ElementKind::Slot => "value",
            ElementKind::Preference => "preference",
            ElementKind::Actor => "actor",
            ElementKind::Right => "right",
        }
    }
}

/// One model element as the language spells it, without its children: the
/// unit of review diffs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// The IR identifier, e.g. `Order.total`.
    pub id: String,
    /// The top-level declaration it belongs to (a class, enumeration or
    /// association name); empty for the model itself.
    pub owner: String,
    pub kind: ElementKind,
    /// The canonical line, e.g. `total: decimal` (one line).
    pub text: String,
    pub description: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::{article, summary};

    #[test]
    fn articles() {
        for (word, want) in [
            ("Order", "An"),
            ("Customer", "A"),
            ("Unary", "A"),
            ("Unit", "A"),
            ("User", "A"),
            ("Update", "An"),
            ("Umbrella", "An"),
            ("Euro", "A"),
            ("Event", "An"),
            ("OneTime", "A"),
            ("Invoice", "An"),
            ("Attribute", "An"),
        ] {
            assert_eq!(article(word, true), want, "{word}");
        }
    }

    #[test]
    fn summaries() {
        assert_eq!(summary("One. Two."), "One.");
        assert_eq!(summary("\n# Heading\nmore"), "Heading");
        assert_eq!(summary("No full stop"), "No full stop");
    }
}
