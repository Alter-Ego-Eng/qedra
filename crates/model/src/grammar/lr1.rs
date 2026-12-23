//! The LALR(1) automaton of a grammar in plain BNF (step 54f): its
//! conflicts say where a grammar that is not LL(1) may still be read
//! without ambiguity, and, when it has none, Englib's `cfg-lr1` certificate
//! proves the grammar unambiguous. States are LR(1) states merged on their
//! core (as Yacc and Bison build them); Englib accepts them when they have
//! no conflict.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::bnf::{Analysis, END};
use crate::grammars::BnfGrammar;

/// An item: a production, how many of its symbols come before the dot.
type Core = (usize, usize);

/// A state: its items with their lookaheads (the kernel and its closure),
/// and where each symbol leads.
#[derive(Debug, Clone)]
pub struct State {
    pub items: BTreeMap<Core, BTreeSet<String>>,
    pub goto: BTreeMap<String, usize>,
}

/// Two actions for one state and lookahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    pub state: usize,
    pub lookahead: String,
    /// The rules whose productions are reduced, or `shift`.
    pub actions: Vec<String>,
}

/// The automaton and its conflicts.
#[derive(Debug, Clone)]
pub struct Automaton {
    pub states: Vec<State>,
    pub conflicts: Vec<Conflict>,
}

/// The LALR(1) automaton of `g`; `a` gives FIRST and the nullable rules.
pub fn automaton(g: &BnfGrammar, a: &Analysis) -> Automaton {
    let terminal = |s: &str| g.terminals.iter().any(|t| t == s);
    let of_rule: BTreeMap<&str, Vec<usize>> =
        g.productions
            .iter()
            .enumerate()
            .fold(BTreeMap::new(), |mut m, (i, p)| {
                m.entry(p.lhs.as_str()).or_insert_with(Vec::new).push(i);
                m
            });
    // FIRST of a sequence followed by the lookaheads `then`.
    let first_then = |rhs: &[String], then: &BTreeSet<String>| -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for s in rhs {
            if terminal(s) {
                out.insert(s.clone());
                return out;
            }
            out.extend(a.first.get(s).into_iter().flatten().cloned());
            if !a.nullable.contains(s) {
                return out;
            }
        }
        out.extend(then.iter().cloned());
        out
    };
    let closure = |kernel: &BTreeMap<Core, BTreeSet<String>>| {
        let mut items = kernel.clone();
        let mut todo: Vec<Core> = items.keys().copied().collect();
        while let Some((p, dot)) = todo.pop() {
            let rhs = &g.productions[p].rhs;
            let Some(b) = rhs.get(dot) else { continue };
            if terminal(b) {
                continue;
            }
            let la = first_then(&rhs[dot + 1..], &items[&(p, dot)]);
            for &q in of_rule.get(b.as_str()).into_iter().flatten() {
                let set = items.entry((q, 0)).or_default();
                let before = set.len();
                set.extend(la.iter().cloned());
                if set.len() != before || before == 0 {
                    todo.push((q, 0));
                }
            }
        }
        items
    };
    let start: BTreeMap<Core, BTreeSet<String>> = of_rule
        .get(g.start.as_str())
        .into_iter()
        .flatten()
        .map(|&p| ((p, 0), BTreeSet::from([END.to_string()])))
        .collect();
    let mut kernels: Vec<BTreeMap<Core, BTreeSet<String>>> = vec![start];
    let mut by_core: BTreeMap<Vec<Core>, usize> = BTreeMap::new();
    by_core.insert(kernels[0].keys().copied().collect(), 0);
    let mut states: Vec<State> = Vec::new();
    let mut todo = vec![0usize];
    while let Some(s) = todo.pop() {
        let items = closure(&kernels[s]);
        // The kernels each symbol after a dot leads to.
        let mut next: BTreeMap<String, BTreeMap<Core, BTreeSet<String>>> = BTreeMap::new();
        for (&(p, dot), la) in &items {
            if let Some(x) = g.productions[p].rhs.get(dot) {
                next.entry(x.clone())
                    .or_default()
                    .entry((p, dot + 1))
                    .or_default()
                    .extend(la.iter().cloned());
            }
        }
        let mut goto = BTreeMap::new();
        for (x, kernel) in next {
            let core: Vec<Core> = kernel.keys().copied().collect();
            let t = match by_core.get(&core) {
                Some(&t) => {
                    let mut grew = false;
                    for (item, la) in kernel {
                        let set = kernels[t].entry(item).or_default();
                        let before = set.len();
                        set.extend(la);
                        grew |= set.len() != before;
                    }
                    if grew && !todo.contains(&t) {
                        todo.push(t);
                    }
                    t
                }
                None => {
                    let t = kernels.len();
                    kernels.push(kernel);
                    by_core.insert(core, t);
                    todo.push(t);
                    t
                }
            };
            goto.insert(x, t);
        }
        let state = State { items, goto };
        if s < states.len() {
            states[s] = state;
        } else {
            while states.len() < s {
                states.push(State {
                    items: BTreeMap::new(),
                    goto: BTreeMap::new(),
                });
            }
            states.push(state);
        }
    }
    // The table: shift on a token after a dot, reduce on the lookaheads of
    // a finished item, accept at the end in the state the start leads to
    // from state 0.
    let accept = states[0].goto.get(&g.start).copied();
    let mut conflicts = Vec::new();
    for (i, st) in states.iter().enumerate() {
        let mut actions: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for (&(p, dot), la) in &st.items {
            let rhs = &g.productions[p].rhs;
            match rhs.get(dot) {
                Some(x) if terminal(x) => {
                    let v = actions.entry(x.as_str()).or_default();
                    if !v.iter().any(|a| a == "shift") {
                        v.push("shift".to_string());
                    }
                }
                Some(_) => {}
                None => {
                    for t in la {
                        actions
                            .entry(t.as_str())
                            .or_default()
                            .push(format!("reduce {}", g.productions[p].lhs));
                    }
                }
            }
        }
        if accept == Some(i) {
            actions.entry(END).or_default().push("accept".to_string());
        }
        for (t, v) in actions {
            if v.len() > 1 {
                conflicts.push(Conflict {
                    state: i,
                    lookahead: t.to_string(),
                    actions: v,
                });
            }
        }
    }
    Automaton { states, conflicts }
}

/// `cfg-lr1`: the automaton, if it has no conflict; `None` otherwise.
pub fn certificate(g: &BnfGrammar, a: &Analysis, m: &Automaton) -> Option<Value> {
    if !m.conflicts.is_empty() {
        return None;
    }
    fn lookaheads(la: &BTreeSet<String>) -> (Vec<&String>, bool) {
        (la.iter().filter(|t| *t != END).collect(), la.contains(END))
    }
    let states: Vec<Value> = m
        .states
        .iter()
        .map(|s| {
            let items: Vec<Value> = s
                .items
                .iter()
                .map(|(&(p, dot), la)| {
                    let (tokens, end) = lookaheads(la);
                    if end {
                        json!({"production": p, "dot": dot, "lookaheads": tokens, "end": true})
                    } else {
                        json!({"production": p, "dot": dot, "lookaheads": tokens})
                    }
                })
                .collect();
            let goto: Vec<Value> = s
                .goto
                .iter()
                .map(|(x, t)| json!({"symbol": x, "state": t}))
                .collect();
            json!({"items": items, "goto": goto})
        })
        .collect();
    let first: Vec<Value> = a
        .first
        .iter()
        .filter(|(_, s)| !s.is_empty())
        .map(|(r, s)| json!({"symbol": r, "tokens": s}))
        .collect();
    Some(json!({
        "kind": "cfg-lr1",
        "name": g.name,
        "grammar": super::certificates::grammar(g),
        "nullable": a.nullable,
        "first": first,
        "states": states,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::printing::from_rules;
    use crate::grammar::{alt, analyse, bnf, lit, r, seq};

    /// A sum written with left recursion (`e = e "+" "x" | "x"`) is not
    /// LL(1), every alternative beginning with `x`, but LR(1): the
    /// automaton reduces `e` before it reads on.
    #[test]
    fn a_grammar_not_ll1_may_be_lr1() {
        let rules = vec![
            ("s", r("e")),
            (
                "e",
                alt(vec![seq(vec![r("e"), lit("+"), lit("x")]), lit("x")]),
            ),
        ];
        let g = bnf(&from_rules("test", &rules));
        let a = analyse(&g);
        assert!(!a.conflicts.is_empty());
        let m = automaton(&g, &a);
        assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
        assert!(certificate(&g, &a, &m).is_some());
    }

    /// `s = s s | "a"` is ambiguous: its automaton has a conflict.
    #[test]
    fn an_ambiguous_grammar_has_a_conflict() {
        let rules = vec![("s", alt(vec![seq(vec![r("s"), r("s")]), lit("a")]))];
        let g = bnf(&from_rules("test", &rules));
        let a = analyse(&g);
        let m = automaton(&g, &a);
        assert!(!m.conflicts.is_empty());
        assert!(certificate(&g, &a, &m).is_none());
    }
}
