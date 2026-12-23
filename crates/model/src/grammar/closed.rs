//! Values that end where they could go on (step 54f). In some grammars
//! an optional part after a value (`such that …`, `sorted by …`, `before
//! …`, `and` and a condition, `, and` and a value) may also belong to a
//! value inside it: `each x of each y of the zone such that …` reads two
//! ways. The language refuses that text: a value written where a word
//! of the catalogue may follow it (`model/grammar/lookahead.tuml`, class
//! `Suffix`) must not end where it could go on with that word; such a
//! value is written in parentheses. This pass writes the rule into the
//! plain BNF, so that each text it accepts has one derivation:
//!
//! 1. Empty derivations are removed: each production comes in a form for
//!    each choice of its optional parts, present or absent, and remembers
//!    the words the absent ones begin with.
//! 2. Each rule is refined by the words that may follow it where it is
//!    used: the words the next part present begins with, or those that
//!    may follow the rule it is the end of. The refined rule keeps only
//!    the forms that do not end where they could go on with one of those
//!    words: those whose own absent parts at the end begin with none of
//!    them, and whose last part is refined in turn.

use std::collections::{BTreeMap, BTreeSet};

use crate::grammars::Production;

type Words = BTreeSet<String>;

/// A production without empty parts: its symbols, and for each the words
/// of the absent parts after it (the last: those at the end).
#[derive(Clone)]
struct Form {
    lhs: String,
    rhs: Vec<String>,
    absent_after: Vec<Words>,
}

/// The productions rewritten from `start`. `helper` names a new rule after
/// a rule.
pub(super) fn closed(
    productions: &mut Vec<Production>,
    terminals: &BTreeSet<String>,
    groups: &[Words],
    start: &str,
    helper: &mut dyn FnMut(&str) -> String,
) {
    if groups.is_empty() {
        return;
    }
    // A word, or two (`, and`: a comma that goes on with a list only when
    // `and` comes next), each a terminal name, joined by a space.
    let keys: Vec<(String, Vec<String>)> = groups
        .iter()
        .flatten()
        .map(|k| (k.clone(), k.split(' ').map(str::to_string).collect()))
        .collect();
    // A set of keys with every group it meets: a value is refused at a
    // group, not at a single key (fewer forms, the same refusals but in
    // contrived texts).
    let whole = |w: &Words| -> Words {
        groups
            .iter()
            .filter(|g| !g.is_disjoint(w))
            .flatten()
            .cloned()
            .collect()
    };
    let (nullable, _) = super::bnf::first_sets(productions, terminals);
    let first2 = first_two(productions, terminals);
    // The keys a symbol's non-empty texts may begin with. A text of one
    // word may begin a key of two: what comes after it is not known here,
    // so it counts (more refused, never fewer).
    let starts = |s: &str| -> Words {
        let prefixes: BTreeSet<Vec<String>> = if terminals.contains(s) {
            BTreeSet::from([vec![s.to_string()]])
        } else {
            first2.get(s).cloned().unwrap_or_default()
        };
        keys.iter()
            .filter(|(_, key)| {
                prefixes.iter().any(|p| {
                    !p.is_empty()
                        && if p.len() >= key.len() {
                            p[..key.len()] == key[..]
                        } else {
                            key[..p.len()] == p[..]
                        }
                })
            })
            .map(|(k, _)| k.clone())
            .collect()
    };
    // 1. The forms of each production.
    let mut forms: Vec<Form> = Vec::new();
    for p in productions.iter() {
        let mut partial: Vec<(Vec<String>, Vec<Words>)> = vec![(Vec::new(), Vec::new())];
        for s in &p.rhs {
            let mut next = Vec::new();
            for (rhs, absent) in &partial {
                let mut keep = rhs.clone();
                keep.push(s.clone());
                let mut a = absent.clone();
                a.push(Words::new());
                next.push((keep, a));
                if nullable.contains(s) {
                    let mut a = absent.clone();
                    let w = starts(s);
                    // Absent at the beginning: what comes before the rule
                    // is followed by FIRST of the rule, which has these
                    // words already.
                    if let Some(last) = a.last_mut() {
                        last.extend(w);
                    }
                    next.push((rhs.clone(), a));
                }
            }
            partial = next;
        }
        for (rhs, absent_after) in partial {
            if !rhs.is_empty() {
                forms.push(Form {
                    lhs: p.lhs.clone(),
                    rhs,
                    absent_after,
                });
            }
        }
    }
    // FIRST of the forms (the same words: the empty text is gone, not a
    // word), and where each rule may end open.
    let mut by_rule: BTreeMap<String, Vec<Form>> = BTreeMap::new();
    for f in forms {
        by_rule.entry(f.lhs.clone()).or_default().push(f);
    }
    let mut open: BTreeMap<String, Words> = BTreeMap::new();
    loop {
        let mut changed = false;
        for (r, fs) in &by_rule {
            let mut add = Words::new();
            for f in fs {
                add.extend(f.absent_after.last().into_iter().flatten().cloned());
                if let Some(last) = f.rhs.last() {
                    add.extend(open.get(last).into_iter().flatten().cloned());
                }
            }
            let set = open.entry(r.clone()).or_default();
            let before = set.len();
            set.extend(add);
            changed |= set.len() != before;
        }
        if !changed {
            break;
        }
    }
    // 2. The rules refined by what may follow them.
    let mut names: BTreeMap<(String, Vec<String>), String> = BTreeMap::new();
    let mut todo: Vec<(String, Words, String)> =
        vec![(start.to_string(), Words::new(), start.to_string())];
    names.insert((start.to_string(), Vec::new()), start.to_string());
    let mut out: Vec<Production> = Vec::new();
    while let Some((rule, follow, name)) = todo.pop() {
        for f in by_rule.get(&rule).into_iter().flatten() {
            let at_end = whole(&f.absent_after.last().cloned().unwrap_or_default());
            if !at_end.is_disjoint(&follow) {
                continue;
            }
            let mut rhs = Vec::new();
            for (k, s) in f.rhs.iter().enumerate() {
                if terminals.contains(s) {
                    rhs.push(s.clone());
                    continue;
                }
                // What follows here in the text: the next part present, or
                // what follows the rule. An absent part is not text: an
                // inner value that could have taken it takes nothing.
                let mut after = Words::new();
                match f.rhs.get(k + 1) {
                    Some(next) => after.extend(starts(next)),
                    None => after.extend(follow.iter().cloned()),
                }
                // Only the groups the rule may end open at matter.
                let after = whole(&after);
                let relevant: Vec<String> = whole(
                    &after
                        .intersection(open.get(s).unwrap_or(&Words::new()))
                        .cloned()
                        .collect(),
                )
                .into_iter()
                .collect();
                let key = (s.clone(), relevant.clone());
                let n = match names.get(&key) {
                    Some(n) => n.clone(),
                    None => {
                        let n = if relevant.is_empty() {
                            s.clone()
                        } else {
                            helper(base(s))
                        };
                        names.insert(key, n.clone());
                        todo.push((s.clone(), relevant.into_iter().collect(), n.clone()));
                        n
                    }
                };
                rhs.push(n);
            }
            out.push(Production {
                lhs: name.clone(),
                rhs,
            });
        }
    }
    drop_unproductive(&mut out, terminals);
    *productions = out;
}

/// The first two words of each rule's texts (fewer for shorter texts, the
/// empty sequence for the empty text).
fn first_two(
    productions: &[Production],
    terminals: &BTreeSet<String>,
) -> BTreeMap<String, BTreeSet<Vec<String>>> {
    let mut first: BTreeMap<String, BTreeSet<Vec<String>>> = BTreeMap::new();
    loop {
        let mut changed = false;
        for p in productions {
            let mut prefixes: BTreeSet<Vec<String>> = BTreeSet::from([Vec::new()]);
            for s in &p.rhs {
                if prefixes.iter().all(|q| q.len() >= 2) {
                    break;
                }
                let of_s: BTreeSet<Vec<String>> = if terminals.contains(s) {
                    BTreeSet::from([vec![s.clone()]])
                } else {
                    first.get(s).cloned().unwrap_or_default()
                };
                let mut next = BTreeSet::new();
                for q in &prefixes {
                    if q.len() >= 2 {
                        next.insert(q.clone());
                        continue;
                    }
                    for r in &of_s {
                        let mut joined = q.clone();
                        joined.extend(r.iter().cloned());
                        joined.truncate(2);
                        next.insert(joined);
                    }
                }
                prefixes = next;
            }
            let set = first.entry(p.lhs.clone()).or_default();
            let before = set.len();
            set.extend(prefixes);
            changed |= set.len() != before;
        }
        if !changed {
            return first;
        }
    }
}

fn base(rule: &str) -> &str {
    rule.split('.').next().unwrap_or(rule)
}

/// Productions that use a rule deriving no text are dropped: a value that
/// always ends where it could go on has no form in such a place.
fn drop_unproductive(productions: &mut Vec<Production>, terminals: &BTreeSet<String>) {
    let mut productive: BTreeSet<String> = BTreeSet::new();
    loop {
        let before = productive.len();
        for p in productions.iter() {
            if p.rhs
                .iter()
                .all(|s| terminals.contains(s) || productive.contains(s))
            {
                productive.insert(p.lhs.clone());
            }
        }
        if productive.len() == before {
            break;
        }
    }
    productions.retain(|p| {
        p.rhs
            .iter()
            .all(|s| terminals.contains(s) || productive.contains(s))
    });
}

#[cfg(test)]
mod tests {
    use crate::grammar::lr1::{automaton, read};
    use crate::grammar::printing::from_rules;
    use crate::grammar::{alt, analyse, bnf, lit, opt, r, seq};
    use crate::grammars::BnfGrammar;
    use std::collections::BTreeSet;

    /// The number of derivations of `tokens` from `symbol` (a small grammar
    /// without left recursion).
    fn derivations(g: &BnfGrammar, symbol: &str, tokens: &[&str]) -> usize {
        if g.terminals.iter().any(|t| t == symbol) {
            return usize::from(tokens == [symbol]);
        }
        g.productions
            .iter()
            .filter(|p| p.lhs == symbol)
            .map(|p| splits(g, &p.rhs, tokens))
            .sum()
    }

    fn splits(g: &BnfGrammar, rhs: &[String], tokens: &[&str]) -> usize {
        match rhs {
            [] => usize::from(tokens.is_empty()),
            // An empty part for helpers of options; the first factor is
            // read first, so recursion stops at a word that does not match.
            [x, rest @ ..] => (0..=tokens.len())
                .map(|k| match derivations(g, x, &tokens[..k]) {
                    0 => 0,
                    d => d * splits(g, rest, &tokens[k..]),
                })
                .sum(),
        }
    }

    /// `v = "x" | "each" v ("such" v)?`: `each each x such x` has two
    /// readings; refined, one (the inner `each` takes `such`), and its
    /// automaton has no conflict. Every text is still read.
    #[test]
    fn a_dangling_suffix_goes_to_the_innermost_value() {
        let rules = vec![
            ("s", seq(vec![r("v"), lit(".")])),
            (
                "v",
                alt(vec![
                    lit("x"),
                    seq(vec![
                        lit("each"),
                        r("v"),
                        opt(seq(vec![lit("such"), r("v")])),
                    ]),
                ]),
            ),
        ];
        let g = from_rules("plain", &rules);
        let plain = bnf(&g);
        let text = [
            r#""each""#,
            r#""each""#,
            r#""x""#,
            r#""such""#,
            r#""x""#,
            r#"".""#,
        ];
        assert_eq!(derivations(&plain, &plain.start, &text), 2);
        let mut refined = plain.clone();
        let terminals: BTreeSet<String> = refined.terminals.iter().cloned().collect();
        let mut n = 0;
        super::closed(
            &mut refined.productions,
            &terminals,
            &[BTreeSet::from([r#""such""#.to_string()])],
            &plain.start,
            &mut |rule| {
                n += 1;
                format!("{rule}.r{n}")
            },
        );
        assert_eq!(derivations(&refined, &refined.start, &text), 1);
        let m = automaton(&refined, &analyse(&refined));
        assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
        let tokens: Vec<String> = text.iter().map(|t| (*t).to_string()).collect();
        assert_eq!(read(&refined, &m, &tokens, None), Ok(()));
        for t in [
            &[r#""each""#, r#""x""#, r#""such""#, r#""x""#, r#"".""#][..],
            &[r#""each""#, r#""each""#, r#""x""#, r#"".""#],
            &[
                r#""each""#,
                r#""each""#,
                r#""x""#,
                r#""such""#,
                r#""x""#,
                r#""such""#,
                r#""x""#,
                r#"".""#,
            ],
        ] {
            assert_eq!(derivations(&refined, &refined.start, t), 1, "{t:?}");
        }
    }
}
