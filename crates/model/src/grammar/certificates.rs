//! Englib certificates for a grammar in plain BNF (step 54f): qed finds,
//! Englib proves. `cfg-useful` shows every production used in some
//! derivation of text from the start; `cfg-ll1`, for a grammar whose every
//! choice the next word decides, shows it unambiguous. The checker
//! (`englib-check`) does not trust the sets written here: it checks that
//! they are closed and that the table covers every lookahead.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::bnf::{Analysis, END};
use crate::grammars::BnfGrammar;

/// The grammar as Englib reads it: tokens, nonterminals, start and the
/// productions, numbered from 0 in their order.
pub(super) fn grammar(g: &BnfGrammar) -> Value {
    let mut nonterminals: Vec<&str> = Vec::new();
    for p in &g.productions {
        if !nonterminals.contains(&p.lhs.as_str()) {
            nonterminals.push(&p.lhs);
        }
    }
    json!({
        "terminals": g.terminals,
        "nonterminals": nonterminals,
        "start": g.start,
        "productions": g
            .productions
            .iter()
            .map(|p| json!({"lhs": p.lhs, "rhs": p.rhs}))
            .collect::<Vec<_>>(),
    })
}

/// `cfg-useful`: for each nonterminal a production deriving text by
/// induction on its rank, and for each but the start a production that
/// reaches it from a lower depth. `None` if a rule derives no text or is
/// not reached.
pub fn useful(g: &BnfGrammar) -> Option<Value> {
    let terminal = |s: &str| g.terminals.iter().any(|t| t == s);
    // Productive: rank by rounds of the fixed point.
    let mut rank: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for round in 0.. {
        let mut added = Vec::new();
        for (i, p) in g.productions.iter().enumerate() {
            if !rank.contains_key(p.lhs.as_str())
                && !added.iter().any(|(l, _)| *l == p.lhs.as_str())
                && p.rhs
                    .iter()
                    .all(|s| terminal(s) || rank.contains_key(s.as_str()))
            {
                added.push((p.lhs.as_str(), i));
            }
        }
        if added.is_empty() {
            break;
        }
        for (l, i) in added {
            rank.insert(l, (i, round));
        }
    }
    // Reachable: depth by breadth-first search from the start.
    let mut depth: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut layer = vec![g.start.as_str()];
    let mut seen = BTreeSet::from([g.start.as_str()]);
    let mut d = 0;
    while !layer.is_empty() {
        let mut next = Vec::new();
        for r in &layer {
            for (i, p) in g
                .productions
                .iter()
                .enumerate()
                .filter(|(_, p)| p.lhs == *r)
            {
                for s in &p.rhs {
                    if !terminal(s) && seen.insert(s.as_str()) {
                        depth.insert(s, (i, d + 1));
                        next.push(s.as_str());
                    }
                }
            }
        }
        layer = next;
        d += 1;
    }
    let nonterminals: BTreeSet<&str> = g.productions.iter().map(|p| p.lhs.as_str()).collect();
    if nonterminals
        .iter()
        .any(|n| !rank.contains_key(n) || !seen.contains(n))
    {
        return None;
    }
    let uses = |m: &BTreeMap<&str, (usize, usize)>| -> Vec<Value> {
        m.iter()
            .map(|(s, (p, r))| json!({"symbol": s, "production": p, "rank": r}))
            .collect()
    };
    Some(json!({
        "kind": "cfg-useful",
        "name": g.name,
        "grammar": grammar(g),
        "productive": uses(&rank),
        "reachable": uses(&depth),
    }))
}

/// `cfg-ll1`: the sets and the table, if every choice is decided by the
/// next word (no conflict); `None` otherwise.
pub fn ll1(g: &BnfGrammar, a: &Analysis) -> Option<Value> {
    if !a.conflicts.is_empty() {
        return None;
    }
    let set = |m: &BTreeMap<String, BTreeSet<String>>| -> Vec<Value> {
        m.iter()
            .filter(|(_, s)| !s.is_empty())
            .map(|(r, s)| {
                let tokens: Vec<&String> = s.iter().filter(|t| *t != END).collect();
                if s.contains(END) {
                    json!({"symbol": r, "tokens": tokens, "end": true})
                } else {
                    json!({"symbol": r, "tokens": tokens})
                }
            })
            .collect()
    };
    let mut table = Vec::new();
    for (i, (p, look)) in g.productions.iter().zip(&a.lookahead).enumerate() {
        for t in look {
            table.push(if t == END {
                json!({"symbol": p.lhs, "end": true, "production": i})
            } else {
                json!({"symbol": p.lhs, "token": t, "production": i})
            });
        }
    }
    Some(json!({
        "kind": "cfg-ll1",
        "name": g.name,
        "grammar": grammar(g),
        "nullable": a.nullable,
        "first": set(&a.first),
        "follow": set(&a.follow),
        "table": table,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::printing::from_rules;
    use crate::grammar::{alt, analyse, bnf, lit, opt, r, seq, star};

    #[test]
    fn an_ll1_grammar_has_both_certificates() {
        let rules = vec![
            (
                "list",
                seq(vec![r("item"), star(seq(vec![lit(","), r("item")]))]),
            ),
            ("item", seq(vec![opt(lit("not")), r("LOWER")])),
        ];
        let g = bnf(&from_rules("test", &rules));
        let a = analyse(&g);
        let u = useful(&g).unwrap();
        assert_eq!(u["kind"], "cfg-useful");
        assert_eq!(u["productive"].as_array().unwrap().len(), 4);
        // The start is not listed as reached.
        assert_eq!(u["reachable"].as_array().unwrap().len(), 3);
        let c = ll1(&g, &a).unwrap();
        assert_eq!(c["nullable"], json!(["item.1", "list.1"]));
        // `list.1` ends the text, or goes on with `,`.
        assert!(
            c["table"]
                .as_array()
                .unwrap()
                .contains(&json!({"symbol": "list.1", "end": true, "production": 0}))
        );
    }

    #[test]
    fn a_grammar_with_conflicts_has_no_ll1_certificate() {
        let rules = vec![
            (
                "s",
                alt(vec![
                    seq(vec![r("list"), lit("a")]),
                    seq(vec![lit("b"), r("list")]),
                ]),
            ),
            ("list", star(lit("a"))),
        ];
        let g = bnf(&from_rules("test", &rules));
        assert!(ll1(&g, &analyse(&g)).is_none());
        assert!(useful(&g).is_some());
    }
}
