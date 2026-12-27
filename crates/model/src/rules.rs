//! The rules every gate and check reports, read from the catalogue
//! (`model/self/diagnostics.tuml`, generated into [`crate::diagnostics`]).
//!
//! A diagnostic's `rule` is the catalogue value written with a dot after its
//! family (`SMReachable` is `SM.Reachable`); code that reacts to a rule
//! matches the catalogue value, so a misspelled rule does not compile.

pub use crate::diagnostics::{
    AssemblyRule, CodeRule, GrammarRule, LanguageRule, MergeRule, ModelRule, OwnershipRule,
    PlatformRule, ProcedureRule, TargetRule, TraceRule, ViewRule,
};

/// A catalogue value's name as reports write it: the family is the leading
/// capitals but the last (`SMReachable` → `SM.Reachable`, `RQName` →
/// `RQ.Name`). The same function as Lean's `Qed.dotted`.
pub fn dotted(name: &str) -> String {
    let capitals = name.chars().take_while(char::is_ascii_uppercase).count();
    let k = capitals.saturating_sub(1);
    format!("{}.{}", &name[..k], &name[k..])
}

/// One rule of the catalogue, whatever gate it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The gate or check, as the catalogue names its list (`ModelRule`).
    pub list: &'static str,
    /// The rule as reports write it (`SM.Reachable`).
    pub code: String,
    /// The element it is about (`state`).
    pub element: String,
    /// Whether it is a warning rather than an error.
    pub warning: bool,
    /// How the rule is proved, as the catalogue says (`exact`, `sound`, `by
    /// definition`, `no false alarm`, `true finding`): `scripts/check-proofs.sh`
    /// compares it with the theorems of the Lean gate.
    pub proof: String,
    /// What it requires, on one line.
    pub specification: String,
}

/// Split a value's description: its first line is `Element: X.` (or `Element:
/// X; a warning.`), then `Proof: P.`, the rest what the rule requires.
fn entry(list: &'static str, name: &str, description: &str) -> Entry {
    let (first, rest) = description.split_once('\n').unwrap_or((description, ""));
    let element = first.trim_start_matches("Element: ").trim_end_matches('.');
    let (element, warning) = match element.strip_suffix("; a warning") {
        Some(e) => (e, true),
        None => (element, false),
    };
    let (proof, rest) = match rest.trim_start().strip_prefix("Proof: ") {
        Some(r) => r.split_once(".\n").unwrap_or((r, "")),
        None => ("", rest),
    };
    let line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    Entry {
        list,
        code: dotted(name),
        element: element.to_string(),
        warning,
        proof: line(proof),
        specification: line(rest),
    }
}

macro_rules! lists {
    ($($t:ident),*) => {
        $(
            impl $t {
                /// The rule as reports write it (`SM.Reachable`).
                pub fn code(&self) -> String {
                    dotted(self.name())
                }
                /// The rule a report names, if it is one of this list.
                pub fn from_code(code: &str) -> Option<Self> {
                    Self::ALL.iter().find(|r| r.code() == code).cloned()
                }
            }
        )*
        /// Every rule of the catalogue, list by list, in the model's order.
        pub fn all() -> Vec<Entry> {
            let mut all = Vec::new();
            $(
                for r in $t::ALL {
                    all.push(entry(stringify!($t), r.name(), r.description()));
                }
            )*
            all
        }
    };
}

lists!(
    ModelRule,
    PlatformRule,
    TargetRule,
    ViewRule,
    TraceRule,
    ProcedureRule,
    LanguageRule,
    AssemblyRule,
    GrammarRule,
    CodeRule,
    MergeRule,
    OwnershipRule
);

/// The Markdown table of one list of the catalogue, as the reference
/// (`docs/reference/diagnostics.md`) shows it.
pub fn markdown(list: &str) -> String {
    let mut s =
        String::from("| Rule | Element | Specification | Proof |\n| --- | --- | --- | --- |\n");
    for e in all().into_iter().filter(|e| e.list == list) {
        let warning = if e.warning { " (warning)" } else { "" };
        s.push_str(&format!(
            "| `{}`{warning} | {} | {} | {} |\n",
            e.code, e.element, e.specification, e.proof
        ));
    }
    s
}

/// Rewrite the tables of a document between `<!-- qed rules LIST -->` and
/// `<!-- end qed rules -->` from the catalogue. Errors name an unknown list.
pub fn update_docs(text: &str) -> Result<String, String> {
    const END: &str = "<!-- end qed rules -->";
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("<!-- qed rules ") {
        let open_end = rest[i..].find("-->").ok_or("unclosed marker")? + i + 3;
        let list = rest[i + 15..open_end - 3].trim();
        if !all().iter().any(|e| e.list == list) {
            return Err(format!("unknown list of rules {list:?}"));
        }
        let close = rest[open_end..]
            .find(END)
            .ok_or(format!("no {END} after the table of {list}"))?
            + open_end;
        out.push_str(&rest[..open_end]);
        out.push('\n');
        out.push_str(&markdown(list));
        out.push_str(END);
        rest = &rest[close + END.len()..];
    }
    out.push_str(rest);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        assert_eq!(dotted("SMReachable"), "SM.Reachable");
        assert_eq!(dotted("SIdentifier"), "S.Identifier");
        assert_eq!(dotted("RQName"), "RQ.Name");
        assert_eq!(
            ModelRule::from_code("SM.Reachable"),
            Some(ModelRule::SMReachable)
        );
        assert_eq!(ModelRule::from_code("SM.Nothing"), None);
    }

    #[test]
    fn every_rule_has_an_element_and_a_specification() {
        let all = all();
        assert!(all.len() > 80);
        for e in &all {
            assert!(
                !e.element.is_empty() && !e.specification.is_empty() && !e.proof.is_empty(),
                "{e:?}"
            );
            // The first line is read whole: no part of it is left in a field.
            assert!(
                !e.element.contains('.') && !e.specification.contains("Proof:"),
                "{e:?}"
            );
        }
        // A report names a rule by its code alone: no two lists share one.
        let mut codes: Vec<_> = all.iter().map(|e| e.code.clone()).collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), all.len(), "a rule listed twice");
    }
}
