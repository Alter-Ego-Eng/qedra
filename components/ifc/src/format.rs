//! The format, which is data: the metamodel and the grammars of this package,
//! one set for each version of IFC, checked and made ready once.

use std::sync::{Arc, OnceLock};

use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;
use qed_model::ir::Model;
use qed_records::Reader;

/// What the records of a building hold.
pub const METAMODEL: &str = include_str!("../metamodels/building.tuml");
/// What can be asked, and what is told.
pub const EDITS: &str = include_str!("../metamodels/edits.tuml");

const STEP: &str = include_str!("../grammars/step.print.ebnf");
const COMMON: &str = include_str!("../grammars/ifc.print.ebnf");

/// A version of IFC this package reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    Ifc2x3,
    Ifc4,
    Ifc4x3,
}

impl Version {
    /// The version that a file's `FILE_SCHEMA` names: its additions and corrections are
    /// written alike.
    pub fn named(name: &str) -> Option<Version> {
        let name = name.trim().to_ascii_uppercase();
        let (base, rest) = name.split_once('_').unwrap_or((&name, ""));
        let published = rest.is_empty() || rest.starts_with("ADD") || rest.starts_with("TC");
        match base {
            _ if !published => None,
            "IFC2X3" => Some(Version::Ifc2x3),
            "IFC4" => Some(Version::Ifc4),
            "IFC4X3" => Some(Version::Ifc4x3),
            _ => None,
        }
    }

    fn own(self) -> (&'static str, &'static str) {
        match self {
            Version::Ifc2x3 => ("ifc2x3", include_str!("../grammars/ifc2x3.print.ebnf")),
            Version::Ifc4 => ("ifc4", include_str!("../grammars/ifc4.print.ebnf")),
            Version::Ifc4x3 => ("ifc4x3", include_str!("../grammars/ifc4x3.print.ebnf")),
        }
    }

    /// The grammar of the version: STEP's, what the versions share, and its own.
    pub fn grammar(self) -> Result<PrintingGrammar, String> {
        let (name, own) = self.own();
        let mut whole = parse_ebnf(name, STEP).map_err(|e| format!("step: {e}"))?;
        for (part, text) in [("ifc", COMMON), (name, own)] {
            let g = parse_ebnf(part, text).map_err(|e| format!("{part}: {e}"))?;
            for rule in g.rules {
                if whole.rules.iter().any(|r| r.name == rule.name) {
                    return Err(format!("{part}: the rule {} is defined twice", rule.name));
                }
                whole.rules.push(rule);
            }
            whole.classes.extend(g.classes);
            whole.carriers.extend(g.carriers);
        }
        Ok(whole)
    }

    /// What reads and writes files of the version.
    pub fn reader(self) -> Result<Arc<Reader>, String> {
        static READERS: [OnceLock<Result<Arc<Reader>, String>>; 3] = [const { OnceLock::new() }; 3];
        READERS[self as usize]
            .get_or_init(|| {
                Reader::new(&self.grammar()?, &model(METAMODEL)?).map_err(|all| format!("{all:?}"))
            })
            .clone()
    }
}

/// A model of this package, read.
pub fn model(text: &str) -> Result<Model, String> {
    qed_model::tuml::parse(text).map_err(|e| format!("{e:?}"))
}

/// The version named by the file's head: what follows `FILE_SCHEMA`.
pub fn schema(text: &str) -> Option<String> {
    let at = text.find("FILE_SCHEMA")?;
    let end = text[at..].find("ENDSEC").map_or(text.len(), |n| at + n);
    let part = &text[at..end];
    let from = part.find('\'')? + 1;
    let to = part[from..].find('\'')?;
    Some(part[from..from + to].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_version_has_a_grammar_that_reads() {
        for v in [Version::Ifc2x3, Version::Ifc4, Version::Ifc4x3] {
            if let Err(e) = v.reader() {
                panic!("{v:?}: {e}");
            }
        }
        for (name, v) in [
            ("IFC2X3", Some(Version::Ifc2x3)),
            ("IFC2X3_TC1", Some(Version::Ifc2x3)),
            ("IFC4_ADD2_TC1", Some(Version::Ifc4)),
            ("ifc4x3_add2", Some(Version::Ifc4x3)),
            ("IFC4X3_RC4", None),
            ("IFC4X1", None),
            ("AP214", None),
        ] {
            assert_eq!(Version::named(name), v, "{name}");
        }
    }
}
