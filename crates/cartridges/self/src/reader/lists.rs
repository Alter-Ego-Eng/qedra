//! Lists whose items are of several kinds, each read into a list of its own:
//! the states inside others, the actions and the transitions of a state
//! machine, in any order. And rules that choose between kinds, each read by a
//! rule of its own.

use qed_model::grammar::reading::items;
use qed_model::grammars::{AssignOperator, Term};

use super::Compiler;
use super::terms::field;

/// The attributes and rules of a choice between items of lists (`"-"
/// attribute+=rule` each).
pub(super) fn kinds_of_items(t: &Term) -> Option<Vec<(&str, &str)>> {
    let Term::Alternatives { options } = t else {
        return None;
    };
    let one = |o| -> Option<(&str, &str)> {
        let all: Vec<&Term> = items(o)
            .into_iter()
            .filter(|t| !matches!(t, Term::Layout { .. }))
            .collect();
        match all.as_slice() {
            [
                Term::Literal { text },
                Term::Assignment {
                    attribute,
                    operator: AssignOperator::AddItem,
                    term,
                },
            ] if text == "-" => match &**term {
                Term::RuleRef { rule } => Some((attribute, rule)),
                _ => None,
            },
            _ => None,
        }
    };
    options.iter().map(one).collect()
}

impl Compiler<'_> {
    /// Code that reads one item of a list of several kinds (`{ "-"
    /// groups+=state_group | "-" transitions+=transition_line }`): the word
    /// after the `-` says which, and the last kind is read when none of the
    /// others begins, so that its reader says what it expected.
    pub(super) fn kinds_of_items(
        &mut self,
        kinds: &[(&str, &str)],
        after: &[Term],
    ) -> Result<(), String> {
        for (_, rule) in kinds {
            self.follows.insert(rule.to_string(), after.to_vec());
        }
        for (k, (attribute, rule)) in kinds.iter().enumerate() {
            let last = k + 1 == kinds.len();
            if last {
                self.line("} else {");
            } else {
                let rule = rule.to_string();
                let starts = self.reading.starts(&Term::RuleRef { rule })?;
                let test = self.tests(1, &starts)?;
                let or = if k == 0 { "" } else { "} else " };
                self.line(&format!("{or}if {test} {{"));
            }
            let read = self.object_read(rule)?;
            let to = field(attribute);
            self.line(&format!("    r.item({read}, &mut p.{to})?;"));
        }
        self.line("}");
        Ok(())
    }

    /// The kinds a rule chooses between, when each of its alternatives is
    /// a kind read by a rule of its own (`#Enumeration enumeration`): it
    /// gives what that rule gives.
    pub(super) fn union(&self, name: &str) -> Result<bool, String> {
        let (body, class) = self.rule(name)?;
        let Term::Alternatives { options } = body else {
            return Ok(false);
        };
        for o in options {
            match items(o).as_slice() {
                [Term::Expectation { .. }] => {}
                [Term::Case { kind }, Term::RuleRef { rule }]
                    if *kind != class && self.rule(rule)?.1 == *kind => {}
                _ => return Ok(false),
            }
        }
        Ok(true)
    }
}
