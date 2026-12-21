//! The grammars in plain BNF (step 54a, `model/self/grammars.tuml`), and the
//! checks qed computes on them before Englib proves them (step 54f).
//!
//! Each option, repetition and nested choice of a rule becomes a helper rule
//! named after it (`condition.2`, the second helper of `condition`), so a
//! finding is reported in the grammar's own terms. Literal words and
//! punctuation are terminals written quoted (`"Rule"`); the classes of words
//! the lexer reads (`UPPER`, `NUMBER`) are terminals by name.

use std::collections::{BTreeMap, BTreeSet};

use super::quote;
use crate::grammars::{BnfGrammar, PrintingGrammar, Production, RuleUse, Term};

/// A grammar in its printing form, in plain BNF: the start is the same.
pub fn bnf(g: &PrintingGrammar) -> BnfGrammar {
    let mut out = Desugar::default();
    for rule in &g.rules {
        let alternatives = out.alternatives(&rule.name, &rule.body);
        for rhs in alternatives {
            out.productions.push(Production {
                lhs: rule.name.clone(),
                rhs,
            });
        }
    }
    let mut uses = BTreeSet::new();
    for p in &out.productions {
        for s in &p.rhs {
            if !out.terminals.contains(s) {
                uses.insert((p.lhs.clone(), s.clone()));
            }
        }
    }
    BnfGrammar {
        name: g.name.clone(),
        start: g.start.clone(),
        terminals: out.terminals.into_iter().collect(),
        productions: out.productions,
        uses: uses
            .into_iter()
            .map(|(user, used)| RuleUse { user, used })
            .collect(),
    }
}

#[derive(Default)]
struct Desugar {
    terminals: BTreeSet<String>,
    productions: Vec<Production>,
    /// Helpers made so far, per rule.
    helpers: BTreeMap<String, usize>,
}

impl Desugar {
    /// The right sides `t` derives, one per alternative.
    fn alternatives(&mut self, rule: &str, t: &Term) -> Vec<Vec<String>> {
        match t {
            Term::Alternatives { options } => options
                .iter()
                .flat_map(|o| self.alternatives(rule, o))
                .collect(),
            _ => {
                let mut rhs = Vec::new();
                self.sequence(rule, t, &mut rhs);
                vec![rhs]
            }
        }
    }

    /// The symbols of `t` in a sequence, appended to `rhs`.
    fn sequence(&mut self, rule: &str, t: &Term, rhs: &mut Vec<String>) {
        match t {
            Term::Literal { text } => {
                let w = quote(text);
                self.terminals.insert(w.clone());
                rhs.push(w);
            }
            Term::Lexeme { class } => {
                self.terminals.insert(class.clone());
                rhs.push(class.clone());
            }
            Term::RuleRef { rule } => rhs.push(rule.clone()),
            Term::Sequence { items } => items.iter().for_each(|x| self.sequence(rule, x, rhs)),
            Term::Alternatives { .. } => {
                let h = self.helper(rule);
                for alt in self.alternatives(rule, t) {
                    self.push(&h, alt);
                }
                rhs.push(h);
            }
            Term::Optional { term } => {
                let h = self.helper(rule);
                self.push(&h, Vec::new());
                for alt in self.alternatives(rule, term) {
                    self.push(&h, alt);
                }
                rhs.push(h);
            }
            // The mapping of a printing grammar adds no word.
            Term::Assignment { term, .. } => self.sequence(rule, term, rhs),
            // Neither the mapping nor the layout of a printing grammar adds a word.
            Term::Case { .. } | Term::Layout { .. } => {}
            Term::Repetition { term } => {
                // `h = ε | x h`: right recursion, as an LL parser reads it.
                let h = self.helper(rule);
                self.push(&h, Vec::new());
                for mut alt in self.alternatives(rule, term) {
                    alt.push(h.clone());
                    self.push(&h, alt);
                }
                rhs.push(h);
            }
        }
    }

    fn helper(&mut self, rule: &str) -> String {
        let n = self.helpers.entry(rule.to_string()).or_default();
        *n += 1;
        format!("{rule}.{n}")
    }

    fn push(&mut self, lhs: &str, rhs: Vec<String>) {
        self.productions.push(Production {
            lhs: lhs.to_string(),
            rhs,
        });
    }
}

/// What qed computes on a BNF grammar: rules that derive no text, and the
/// rules whose choice the next word does not decide (LL(1) conflicts).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Analysis {
    /// Rules from which no text of terminals can be derived.
    pub useless: Vec<String>,
    /// For each rule whose alternatives start alike: the words two of its
    /// alternatives can both start with (or that may follow an empty one).
    pub conflicts: BTreeMap<String, BTreeSet<String>>,
}

/// The empty word in FIRST sets.
const EMPTY: &str = "";

/// Useless rules and LL(1) conflicts, by the usual fixed points (nullable,
/// FIRST, FOLLOW).
pub fn analyse(g: &BnfGrammar) -> Analysis {
    let terminal = |s: &str| g.terminals.iter().any(|t| t == s);
    let rules: BTreeSet<&str> = g.productions.iter().map(|p| p.lhs.as_str()).collect();

    // Productive rules: some production derives terminals only.
    let mut productive: BTreeSet<&str> = BTreeSet::new();
    loop {
        let before = productive.len();
        for p in &g.productions {
            if p.rhs
                .iter()
                .all(|s| terminal(s) || productive.contains(s.as_str()))
            {
                productive.insert(&p.lhs);
            }
        }
        if productive.len() == before {
            break;
        }
    }

    // FIRST of each rule, with EMPTY when it derives the empty text.
    let mut first: BTreeMap<&str, BTreeSet<String>> =
        rules.iter().map(|r| (*r, BTreeSet::new())).collect();
    let first_of = |rhs: &[String], first: &BTreeMap<&str, BTreeSet<String>>| {
        let mut out = BTreeSet::new();
        for s in rhs {
            if terminal(s) {
                out.insert(s.clone());
                return out;
            }
            let f = first.get(s.as_str()).cloned().unwrap_or_default();
            let nullable = f.contains(EMPTY);
            out.extend(f.into_iter().filter(|x| x != EMPTY));
            if !nullable {
                return out;
            }
        }
        out.insert(EMPTY.to_string());
        out
    };
    loop {
        let mut changed = false;
        for p in &g.productions {
            let f = first_of(&p.rhs, &first);
            let set = first.entry(&p.lhs).or_default();
            let before = set.len();
            set.extend(f);
            changed |= set.len() != before;
        }
        if !changed {
            break;
        }
    }

    // FOLLOW of each rule; the end of the text is `$`.
    let mut follow: BTreeMap<&str, BTreeSet<String>> =
        rules.iter().map(|r| (*r, BTreeSet::new())).collect();
    follow
        .entry(g.start.as_str())
        .or_default()
        .insert("$".to_string());
    loop {
        let mut changed = false;
        for p in &g.productions {
            for (i, s) in p.rhs.iter().enumerate() {
                if terminal(s) || !rules.contains(s.as_str()) {
                    continue;
                }
                let rest = first_of(&p.rhs[i + 1..], &first);
                let mut add: BTreeSet<String> =
                    rest.iter().filter(|x| *x != EMPTY).cloned().collect();
                if rest.contains(EMPTY) {
                    add.extend(follow.get(p.lhs.as_str()).cloned().unwrap_or_default());
                }
                let set = follow.entry(s.as_str()).or_default();
                let before = set.len();
                set.extend(add);
                changed |= set.len() != before;
            }
        }
        if !changed {
            break;
        }
    }

    // Conflicts: two alternatives of a rule whose lookahead sets meet.
    let mut conflicts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for r in &rules {
        let looks: Vec<BTreeSet<String>> = g
            .productions
            .iter()
            .filter(|p| p.lhs == *r)
            .map(|p| {
                let f = first_of(&p.rhs, &first);
                let mut l: BTreeSet<String> = f.iter().filter(|x| *x != EMPTY).cloned().collect();
                if f.contains(EMPTY) {
                    l.extend(follow.get(r).cloned().unwrap_or_default());
                }
                l
            })
            .collect();
        for (i, a) in looks.iter().enumerate() {
            for b in &looks[i + 1..] {
                let shared: Vec<String> = a.intersection(b).cloned().collect();
                if !shared.is_empty() {
                    conflicts.entry(r.to_string()).or_default().extend(shared);
                }
            }
        }
    }

    Analysis {
        useless: rules
            .iter()
            .filter(|r| !productive.contains(*r))
            .map(|r| r.to_string())
            .collect(),
        conflicts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::printing::from_rules;
    use crate::grammar::{alt, lit, opt, r, seq, star};

    fn bnf(name: &str, rules: &[(&'static str, crate::grammar::G)]) -> BnfGrammar {
        super::bnf(&from_rules(name, rules))
    }

    #[test]
    fn options_and_repetitions_become_helper_rules() {
        let rules = vec![
            (
                "list",
                seq(vec![r("item"), star(seq(vec![lit(","), r("item")]))]),
            ),
            ("item", seq(vec![opt(lit("not")), r("LOWER")])),
        ];
        let g = bnf("test", &rules);
        let shown: Vec<String> = g
            .productions
            .iter()
            .map(|p| format!("{} = {}", p.lhs, p.rhs.join(" ")))
            .collect();
        assert_eq!(
            shown,
            [
                "list.1 = ",
                "list.1 = \",\" item list.1",
                "list = item list.1",
                "item.1 = ",
                "item.1 = \"not\"",
                "item = item.1 LOWER",
            ]
        );
        assert_eq!(g.terminals, ["\",\"", "\"not\"", "LOWER"]);
        let a = analyse(&g);
        assert!(a.useless.is_empty() && a.conflicts.is_empty(), "{a:?}");
    }

    #[test]
    fn finds_conflicts_and_useless_rules() {
        let rules = vec![
            (
                "s",
                alt(vec![
                    seq(vec![lit("a"), lit("b")]),
                    seq(vec![lit("a"), lit("c")]),
                    r("loop"),
                ]),
            ),
            ("loop", seq(vec![lit("x"), r("loop")])),
        ];
        let a = analyse(&bnf("test", &rules));
        assert_eq!(a.useless, ["loop"]);
        assert_eq!(a.conflicts["s"], BTreeSet::from(["\"a\"".to_string()]));
    }
}
