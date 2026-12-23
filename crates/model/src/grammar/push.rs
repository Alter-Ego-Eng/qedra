//! A grammar rewritten so that its LR(1) automaton decides with one word
//! where the plain grammar needs two or three (step 54f): the same
//! language, for the LR(1) check and its certificate.
//!
//! Where a rule `S` may end with an empty part `h` and the word `t` both
//! follows `S` and begins `h`'s other texts (`add the size to the count`
//! beside `2 to the power of the bits`), the automaton must decide whether
//! `h` is empty before it has read past `t`. The word is copied into the
//! end of `S` instead: `S t` becomes `S⟨t⟩`, whose texts are those of `S`
//! followed by `t`, written by copying `t` along the right edge of `S`'s
//! productions. Both readings then read `t` first and decide on the words
//! after it. A word that comes from a rule after `S` (`and` beginning the
//! rest of a condition) is brought next to `S` by writing that rule's
//! alternatives in place first.
//!
//! Each round rewrites the places of the current conflicts and is kept
//! only if the automaton has fewer conflicts after it.

use std::collections::{BTreeMap, BTreeSet};

use super::bnf::{analyse, first_sets};
use super::lr1::automaton;
use crate::grammars::{BnfGrammar, Production};

/// Rounds at most; each removes at least one conflict.
const ROUNDS: usize = 12;
/// The rewritten grammar may have at most this many times the
/// productions of the plain one.
const GROWTH: usize = 4;
/// Levels of rules written in place to bring a word next to a rule.
const SPLICES: usize = 4;

/// `g` rewritten so that its LALR(1) automaton has as few conflicts as
/// these rewritings give, with the same language.
pub fn pushed(g: &BnfGrammar) -> BnfGrammar {
    let terminals: BTreeSet<String> = g.terminals.iter().cloned().collect();
    let mut best = g.clone();
    let mut conflicts = count(&best);
    let mut made = 0usize;
    for _ in 0..ROUNDS {
        if conflicts == 0 {
            break;
        }
        let pairs = pairs(&best);
        // Each place alone, kept when the automaton has fewer conflicts.
        let mut improved = false;
        for (h, t) in &pairs {
            if !terminals.contains(t) {
                continue;
            }
            for way in [Way::Push, Way::Expand] {
                let mut next = best.clone();
                match way {
                    Way::Push => push(&mut next.productions, &terminals, h, t, &mut made),
                    Way::Expand => expand(&mut next.productions, &terminals, h, t),
                }
                prune(&mut next.productions, &terminals, &g.start);
                if next.productions.len() > GROWTH * g.productions.len() {
                    continue;
                }
                let mut after = count(&next);
                if matches!(way, Way::Push) {
                    // Words carried in may meet an empty part before them
                    // (`, 3` a list's or the next case's): written in place.
                    (next, after) = expanded(next, after, &terminals, &g.start);
                }
                if after < conflicts {
                    best = next;
                    conflicts = after;
                    improved = true;
                    break;
                }
            }
        }
        if !improved {
            break;
        }
    }
    best
}

/// The two rewritings.
#[derive(Clone, Copy)]
enum Way {
    /// Copy the words after a rule into its end ([`push`]).
    Push,
    /// Write an empty part's alternatives in place ([`expand`]).
    Expand,
}

/// Where the empty part `h` stands before words that may begin with `t`
/// (`negative` before a number, beside a number that begins another
/// value), its alternatives are written in place: the automaton then reads
/// `t` before it decides, instead of deciding first that `h` is empty.
fn expand(productions: &mut Vec<Production>, terminals: &BTreeSet<String>, h: &str, t: &str) {
    let (nullable, first) = first_sets(productions, terminals);
    let starts = |rest: &[String]| {
        let mut words = BTreeSet::new();
        for x in rest {
            if terminals.contains(x) {
                words.insert(x.clone());
                return words;
            }
            words.extend(first.get(x).cloned().unwrap_or_default());
            if !nullable.contains(x) {
                return words;
            }
        }
        words
    };
    let alternatives: Vec<Vec<String>> = productions
        .iter()
        .filter(|p| p.lhs == h)
        .map(|p| p.rhs.clone())
        .collect();
    if alternatives.iter().any(|a| a.iter().any(|x| x == h)) {
        // A repetition: written in place, it would stay.
        return;
    }
    let mut out = Vec::new();
    for p in productions.iter() {
        match (0..p.rhs.len()).find(|&i| p.rhs[i] == h && starts(&p.rhs[i + 1..]).contains(t)) {
            Some(i) => {
                for a in &alternatives {
                    let mut rhs = p.rhs[..i].to_vec();
                    rhs.extend(a.iter().cloned());
                    rhs.extend(p.rhs[i + 1..].iter().cloned());
                    out.push(Production {
                        lhs: p.lhs.clone(),
                        rhs,
                    });
                }
            }
            None => out.push(p.clone()),
        }
    }
    *productions = out;
}

/// `g` with empty parts written in place where that removes conflicts,
/// with its conflicts counted.
fn expanded(
    mut g: BnfGrammar,
    mut conflicts: usize,
    terminals: &BTreeSet<String>,
    start: &str,
) -> (BnfGrammar, usize) {
    for _ in 0..ROUNDS {
        let pairs = pairs(&g);
        let mut improved = false;
        for (h, t) in &pairs {
            let mut next = g.clone();
            expand(&mut next.productions, terminals, h, t);
            prune(&mut next.productions, terminals, start);
            let after = count(&next);
            if after < conflicts {
                (g, conflicts, improved) = (next, after, true);
            }
        }
        if !improved {
            break;
        }
    }
    (g, conflicts)
}

/// The empty parts reduced in a conflict with a shift, and the word.
fn pairs(g: &BnfGrammar) -> BTreeSet<(String, String)> {
    automaton(g, &analyse(g))
        .conflicts
        .iter()
        .filter(|c| c.actions.iter().any(|a| a == "shift"))
        .flat_map(|c| {
            c.actions
                .iter()
                .filter_map(|a| a.strip_prefix("reduce "))
                .map(|h| (h.to_string(), c.lookahead.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn count(g: &BnfGrammar) -> usize {
    automaton(g, &analyse(g)).conflicts.len()
}

/// Copies `t` into the rules that may end with `h` where `t` follows them.
fn push(
    productions: &mut Vec<Production>,
    terminals: &BTreeSet<String>,
    h: &str,
    t: &str,
    made: &mut usize,
) {
    let (nullable, first) = first_sets(productions, terminals);
    let nullable_all = |s: &[String]| s.iter().all(|x| nullable.contains(x));
    // The rules whose texts may end with a text of `h`.
    let mut edge: BTreeSet<String> = BTreeSet::from([h.to_string()]);
    loop {
        let before = edge.len();
        for p in productions.iter() {
            for (i, s) in p.rhs.iter().enumerate() {
                if edge.contains(s) && nullable_all(&p.rhs[i + 1..]) {
                    edge.insert(p.lhs.clone());
                }
            }
        }
        if edge.len() == before {
            break;
        }
    }
    let by_rule = |ps: &[Production]| {
        let mut m: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
        for p in ps {
            m.entry(p.lhs.clone()).or_default().push(p.rhs.clone());
        }
        m
    };
    // 1. `S N` where `N` may begin with `t`: `N`'s alternatives in place,
    // a few levels deep, until `t` follows `S`.
    for _ in 0..SPLICES {
        let before = productions.len();
        splice(productions, terminals, &edge, &first, t);
        if productions.len() == before {
            break;
        }
    }
    let _ = by_rule;
    // 2. `S t …` becomes `S⟨t …⟩`, with the rest of the production: the
    // word that decides may come after several (`to the power of` beside
    // `to the count`), or inside the next rule (`and the same` beside `and
    // the size is`).
    let rules = by_rule(productions);
    let (nullable, _) = first_sets(productions, terminals);
    // A rule `S⟨w⟩` is named `S.then.N`; `plus`: its texts without `w`
    // alone.
    type Key = (String, bool, Vec<String>);
    let mut names: BTreeMap<Key, String> = BTreeMap::new();
    let mut todo: Vec<(Key, String)> = Vec::new();
    let mut name = |s: &str, plus: bool, w: &[String], todo: &mut Vec<(Key, String)>| -> String {
        let key = (s.to_string(), plus, w.to_vec());
        names
            .entry(key.clone())
            .or_insert_with(|| {
                *made += 1;
                let n = format!("{s}.then.{made}");
                todo.push((key, n.clone()));
                n
            })
            .clone()
    };
    let mut out: Vec<Production> = Vec::new();
    for p in productions.iter() {
        let mut rhs = Vec::new();
        let mut i = 0;
        while i < p.rhs.len() {
            let s = &p.rhs[i];
            if edge.contains(s) && p.rhs.get(i + 1).is_some_and(|x| x == t) {
                let run = p.rhs[i + 1..].to_vec();
                rhs.push(name(s, false, &run, &mut todo));
                i += 1 + run.len();
            } else {
                rhs.push(s.clone());
                i += 1;
            }
        }
        out.push(Production {
            lhs: p.lhs.clone(),
            rhs,
        });
    }
    // The texts of `rhs` followed by `w` (`plus`: but not `w` alone).
    fn ends(
        rhs: &[String],
        w: &[String],
        plus: bool,
        edge: &BTreeSet<String>,
        nullable: &BTreeSet<String>,
        name: &mut dyn FnMut(&str, bool) -> String,
    ) -> Vec<Vec<String>> {
        let Some((last, before)) = rhs.split_last() else {
            return if plus { vec![] } else { vec![w.to_vec()] };
        };
        // A part that cannot end with the empty part, and is never empty, is
        // read whole, then `w`: only the path to the empty part is copied
        // (through parts that may be empty, which may leave it last).
        if !edge.contains(last) && !nullable.contains(last) {
            let mut r = rhs.to_vec();
            r.extend(w.iter().cloned());
            return vec![r];
        }
        let mut r = before.to_vec();
        r.push(name(last, true));
        let mut all = vec![r];
        if nullable.contains(last) {
            all.extend(ends(before, w, plus, edge, nullable, name));
        }
        all
    }
    while let Some(((s, plus, w), lhs)) = todo.pop() {
        for alt in rules.get(&s).into_iter().flatten() {
            let mut more = Vec::new();
            let mut nm = |x: &str, pl: bool| name(x, pl, &w, &mut more);
            for rhs in ends(alt, &w, plus, &edge, &nullable, &mut nm) {
                out.push(Production {
                    lhs: lhs.clone(),
                    rhs,
                });
            }
            todo.extend(more);
        }
    }
    *productions = out;
}

/// One level of step 1 of [`push`]: in each production where a rule of
/// `edge` is followed by a rule that may begin with `t`, that rule's
/// alternatives are written in place.
fn splice(
    productions: &mut Vec<Production>,
    terminals: &BTreeSet<String>,
    edge: &BTreeSet<String>,
    first: &BTreeMap<String, BTreeSet<String>>,
    t: &str,
) {
    let mut rules: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    for p in productions.iter() {
        rules.entry(p.lhs.clone()).or_default().push(p.rhs.clone());
    }
    let mut spliced = Vec::new();
    for p in productions.iter() {
        let at = (0..p.rhs.len().saturating_sub(1)).find(|&i| {
            edge.contains(&p.rhs[i])
                && !terminals.contains(&p.rhs[i + 1])
                && p.rhs[i + 1] != p.lhs
                && first.get(&p.rhs[i + 1]).is_some_and(|f| f.contains(t))
        });
        match at {
            Some(i) => {
                for alt in &rules[&p.rhs[i + 1]] {
                    let mut rhs = p.rhs[..=i].to_vec();
                    rhs.extend(alt.iter().cloned());
                    rhs.extend(p.rhs[i + 2..].iter().cloned());
                    spliced.push(Production {
                        lhs: p.lhs.clone(),
                        rhs,
                    });
                }
            }
            None => spliced.push(p.clone()),
        }
    }
    *productions = spliced;
}

/// Drops productions that derive no text and rules the start does not
/// reach.
fn prune(productions: &mut Vec<Production>, terminals: &BTreeSet<String>, start: &str) {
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
    let mut reached = BTreeSet::from([start.to_string()]);
    let mut todo = vec![start.to_string()];
    while let Some(r) = todo.pop() {
        for p in productions.iter().filter(|p| p.lhs == r) {
            for s in &p.rhs {
                if !terminals.contains(s) && reached.insert(s.clone()) {
                    todo.push(s.clone());
                }
            }
        }
    }
    productions.retain(|p| reached.contains(&p.lhs));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::lr1::reads;
    use crate::grammar::printing::from_rules;
    use crate::grammar::{Start, alt, bnf, lit, opt, r, rules, seq};

    /// The texts of the repository under `dir` (recursively) ending with
    /// `ext`, but those under the directories `skip`.
    fn texts(dir: &str, ext: &str, skip: &[&str]) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut todo = vec![std::path::PathBuf::from(dir)];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).expect("a directory") {
                let path = e.expect("an entry").path();
                let name = path.display().to_string();
                if path.is_dir() {
                    if !skip.iter().any(|s| name.ends_with(s)) {
                        todo.push(path);
                    }
                } else if name.ends_with(ext) {
                    out.push((name, std::fs::read_to_string(&path).expect("a text")));
                }
            }
        }
        out
    }

    /// `e = "x" ("to" "the" "power" "x")?` and `s = "add" e "to" "the" "y"
    /// | "show" e "."`: the plain grammar needs three words to know whether
    /// the exponent is there; rewritten, one, with the same texts.
    #[test]
    fn words_after_a_rule_are_carried_into_it() {
        let rules = vec![
            (
                "s",
                alt(vec![
                    seq(vec![lit("add"), r("e"), lit("to"), lit("the"), lit("y")]),
                    seq(vec![lit("show"), r("e"), lit(".")]),
                ]),
            ),
            (
                "e",
                seq(vec![
                    lit("x"),
                    opt(seq(vec![lit("to"), lit("the"), lit("power"), lit("x")])),
                ]),
            ),
        ];
        let g = bnf(&from_rules("test", &rules));
        assert!(count(&g) > 0);
        let p = pushed(&g);
        let m = automaton(&p, &analyse(&p));
        assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
        for text in [
            "add x to the y",
            "add x to the power x to the y",
            "show x to the power x .",
            "show x .",
        ] {
            assert_eq!(reads(&p, &m, text), Ok(()), "{text}");
        }
        assert!(reads(&p, &m, "add x to the power to the y").is_err());
    }

    /// qed's model and patch grammars, rewritten, are LALR(1) without
    /// conflict, and still read every model and patch of the repository:
    /// the rewriting kept their language.
    #[test]
    fn qed_s_grammars_rewritten_have_no_conflict_and_read_every_text() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let models = texts(
            &format!("{root}/model"),
            ".tuml",
            &["targets", "transformations", "units", "lexicon"],
        );
        // Session rounds the parser refused are refused here too: not read.
        let invalid = |path: &str| {
            let Some((dir, round)) = path.rsplit_once("/round-") else {
                return false;
            };
            let Some(n) = round
                .strip_suffix(".tpatch")
                .and_then(|n| n.parse::<usize>().ok())
            else {
                return false;
            };
            let transcript = std::fs::read_to_string(format!("{dir}/transcript.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
            transcript.is_some_and(|t| t["rounds"][n - 1]["outcome"] == "invalid")
        };
        let patches: Vec<(String, String)> = texts(&format!("{root}/model"), ".tpatch", &[])
            .into_iter()
            .filter(|(path, _)| !invalid(path))
            .collect();
        assert!(models.len() > 50 && patches.len() > 40);
        for (name, start, files) in [
            ("model", Start::Model, &models),
            ("patch", Start::Patch, &patches),
        ] {
            let g = pushed(&bnf(&from_rules(name, &rules(start, None))));
            let m = automaton(&g, &analyse(&g));
            assert!(m.conflicts.is_empty(), "{name}: {:?}", m.conflicts);
            let unread: Vec<String> = files
                .iter()
                .filter_map(|(path, text)| {
                    reads(&g, &m, text).err().map(|e| format!("{path}: {e}"))
                })
                .collect();
            assert!(unread.is_empty(), "{name}:\n{}", unread.join("\n"));
        }
    }
}
