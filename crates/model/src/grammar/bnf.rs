//! The grammars in plain BNF (step 54a, `model/self/grammars.tuml`), and the
//! checks qed computes on them before Englib proves them (step 54f).
//!
//! Each option, repetition and nested choice of a rule becomes a helper rule
//! named after it (`condition.2`, the second helper of `condition`), so a
//! finding is reported in the grammar's own terms. Literal words and
//! punctuation are terminals written quoted (`"Rule"`); the classes of words
//! the lexer reads (`UPPER`, `NUMBER`) are terminals by name.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::quote;
use crate::grammars::{BnfGrammar, PrintingGrammar, Production, RuleUse, Term};

/// A grammar in its printing form, in plain BNF: the start is the same.
pub fn bnf(g: &PrintingGrammar) -> BnfGrammar {
    let g = &*super::printing::as_printed(g);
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
    // Values that end where they could go on with a word that follows
    // them are refused (`model/grammar/lookahead.tuml`, `Suffix`).
    let words: Vec<BTreeSet<String>> = super::lookahead::suffixes(&g.name)
        .iter()
        .map(|group| {
            group
                .iter()
                .map(|key| {
                    // `, and`: two words; `, LOWER`: a comma, then a word
                    // of that class.
                    key.split_whitespace()
                        .map(|w| {
                            if w.chars().all(|c| c.is_ascii_uppercase()) {
                                w.to_string()
                            } else {
                                quote(w)
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect()
        })
        .collect();
    let refined = !words.is_empty();
    let mut helpers = std::mem::take(&mut out.helpers);
    super::closed::closed(
        &mut out.productions,
        &out.terminals,
        &words,
        &g.start,
        &mut |rule| {
            let n = helpers.entry(rule.to_string()).or_default();
            *n += 1;
            format!("{rule}.{n}")
        },
    );
    out.helpers = helpers;
    out.left_factor();
    // Each round copies one rule in; a grammar of qed's needs at most a
    // few dozen.
    // A grammar refined so is checked by its LR(1) automaton, which needs
    // no rule copied in; copying would multiply its refined rules.
    for _ in 0..if refined { 0 } else { 400 } {
        if !out.inline_clashing() && !out.continue_into() {
            break;
        }
        out.left_factor();
    }
    out.drop_unreachable(&g.start);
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
            Term::Case { .. } | Term::Layout { .. } | Term::Expectation { .. } => {}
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

    /// Alternatives of a rule that begin with the same symbols become one,
    /// the shared symbols followed by a helper for the rest, until no two
    /// alternatives of a rule share their first symbol: the same language,
    /// with fewer choices the next word does not decide. A helper is named
    /// after the rule it was made for, numbered after the others.
    fn left_factor(&mut self) {
        // How many alternatives begin alike, so that the others are not
        // looked for: a grammar has hundreds of rules, nearly all apart.
        let mut alike: HashMap<(String, String), usize> = HashMap::new();
        for p in &self.productions {
            if let Some(first) = p.rhs.first() {
                *alike.entry((p.lhs.clone(), first.clone())).or_default() += 1;
            }
        }
        let mut i = 0;
        while i < self.productions.len() {
            let lhs = self.productions[i].lhs.clone();
            let Some(first) = self.productions[i].rhs.first().cloned() else {
                i += 1;
                continue;
            };
            let key = (lhs.clone(), first.clone());
            if alike.get(&key).is_none_or(|n| *n < 2) {
                i += 1;
                continue;
            }
            let same: Vec<usize> = (i..self.productions.len())
                .filter(|&j| {
                    self.productions[j].lhs == lhs
                        && self.productions[j].rhs.first() == Some(&first)
                })
                .collect();
            if same.len() < 2 {
                i += 1;
                continue;
            }
            // The longest prefix they all share.
            let shared = (1..)
                .take_while(|&n| {
                    let p = &self.productions[same[0]].rhs;
                    n <= p.len()
                        && same.iter().all(|&j| {
                            let q = &self.productions[j].rhs;
                            n <= q.len() && q[..n] == p[..n]
                        })
                })
                .last()
                .expect("they share their first symbol");
            let base = lhs.split('.').next().unwrap_or(&lhs).to_string();
            let h = self.helper(&base);
            let rests: Vec<Vec<String>> = same
                .iter()
                .map(|&j| self.productions[j].rhs[shared..].to_vec())
                .collect();
            let mut rhs = self.productions[i].rhs[..shared].to_vec();
            rhs.push(h.clone());
            self.productions[i].rhs = rhs;
            for &j in same[1..].iter().rev() {
                self.productions.remove(j);
            }
            alike.insert(key, 1);
            for rest in rests {
                if let Some(first) = rest.first() {
                    *alike.entry((h.clone(), first.clone())).or_default() += 1;
                }
                self.push(&h, rest);
            }
            // The same production is looked at again: its helper may share
            // more.
        }
    }

    /// An alternative that begins with a rule whose own alternatives begin
    /// with the first word of another alternative (`"is" …` beside
    /// `accepted`, whose phrases begin with `is`; an option `ε | "not"`
    /// before `between` beside `"not" "equal"`), is replaced by that rule's
    /// alternatives followed by the rest, so that [`Self::left_factor`] can
    /// join them. Only a rule
    /// that does not begin with itself, and with few alternatives, is
    /// copied in. Whether anything changed.
    fn inline_clashing(&mut self) -> bool {
        const FEW: usize = 24;
        let mut by_rule: BTreeMap<&str, Vec<&Vec<String>>> = BTreeMap::new();
        for p in &self.productions {
            by_rule.entry(p.lhs.as_str()).or_default().push(&p.rhs);
        }
        // The rules each rule's alternatives begin with: copying in a rule
        // that begins, through them, with itself would never end.
        let mut uses: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for p in &self.productions {
            let used = uses.entry(p.lhs.as_str()).or_default();
            used.extend(
                p.rhs
                    .first()
                    .filter(|x| !self.terminals.contains(*x))
                    .map(String::as_str),
            );
        }
        let mut recursive: BTreeMap<String, bool> = BTreeMap::new();
        let mut chosen = None;
        for i in 0..self.productions.len() {
            let lhs = self.productions[i].lhs.clone();
            let Some(n) = self.productions[i].rhs.first().cloned() else {
                continue;
            };
            if n == lhs || self.terminals.contains(&n) {
                continue;
            }
            let Some(own) = by_rule.get(n.as_str()) else {
                continue;
            };
            if own.len() > FEW
                || *recursive
                    .entry(n.clone())
                    .or_insert_with(|| derives_itself(&uses, &n))
            {
                continue;
            }
            let rest = &self.productions[i].rhs[1..];
            // The symbols the copy would begin with: those of the rule's
            // alternatives, and the first of the rest if one is empty.
            let mut starts: BTreeSet<&String> = own.iter().filter_map(|r| r.first()).collect();
            if own.iter().any(|r| r.is_empty()) {
                starts.extend(rest.first());
                // And the first symbols of that rule's alternatives.
                if let Some(next) = rest.first().and_then(|f| by_rule.get(f.as_str())) {
                    starts.extend(next.iter().filter_map(|r| r.first()));
                }
            }
            // Another alternative begins with one of those symbols, or
            // with a rule one of whose alternatives does.
            let clash = by_rule[lhs.as_str()].iter().any(|r| {
                !std::ptr::eq(*r, &self.productions[i].rhs)
                    && r.first().is_some_and(|f| {
                        starts.contains(f)
                            || by_rule.get(f.as_str()).is_some_and(|other| {
                                other
                                    .iter()
                                    .any(|o| o.first().is_some_and(|g| starts.contains(g)))
                            })
                    })
            });
            if !clash {
                continue;
            }
            let rest = rest.to_vec();
            let copies: Vec<Production> = own
                .iter()
                .map(|r| {
                    let mut r = (*r).clone();
                    r.extend(rest.iter().cloned());
                    Production {
                        lhs: lhs.clone(),
                        rhs: r,
                    }
                })
                .collect();
            chosen = Some((i, copies));
            break;
        }
        let Some((i, mut copies)) = chosen else {
            return false;
        };
        {
            let first = copies.remove(0);
            self.productions[i] = first;
            for (k, p) in copies.into_iter().enumerate() {
                self.productions.insert(i + 1 + k, p);
            }
        }
        true
    }

    /// An option or repetition `h` (`h = ε | x h`, `h = ε | x`) used once,
    /// in `A = α h β`, where `x` and `β` may begin with the same word: the
    /// end of `h` is not decided by the next word. `h` is replaced by `h'`,
    /// which carries `β` (`h' = β | x h'`, `h' = β | x β`), so `A = α h'`:
    /// the same language, in which [`Self::left_factor`] joins `x` and `β`.
    /// Whether anything changed.
    fn continue_into(&mut self) -> bool {
        let (nullable, first) = first_sets(&self.productions, &self.terminals);
        let starts = |seq: &[String]| -> BTreeSet<String> {
            let mut out = BTreeSet::new();
            for s in seq {
                if self.terminals.contains(s) {
                    out.insert(s.clone());
                    return out;
                }
                out.extend(first.get(s).into_iter().flatten().cloned());
                if !nullable.contains(s) {
                    return out;
                }
            }
            out
        };
        let mut used: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
        for (i, p) in self.productions.iter().enumerate() {
            for (k, s) in p.rhs.iter().enumerate() {
                if !self.terminals.contains(s) && *s != p.lhs {
                    used.entry(s.as_str()).or_default().push((i, k));
                }
            }
        }
        // The place a rule used once is used at.
        let once = |r: &str| match used.get(r).map(Vec::as_slice) {
            Some(&[(i, k)]) if self.productions[i].lhs != r => Some((i, k)),
            _ => None,
        };
        let mut chosen = None;
        let mut lift = None;
        for (h, places) in &used {
            // Used once, outside its own productions.
            let [(i, k)] = places[..] else { continue };
            // At the end of its rule, what follows `h` is what follows the
            // rule: found where the rule is used, if it is used once (and
            // so on up).
            let mut at = (i, k);
            // The rule used at `at`, the top of the chain.
            let mut top = None;
            while at.1 + 1 == self.productions[at.0].rhs.len() {
                let r = &self.productions[at.0].lhs;
                match once(r) {
                    Some(up) => {
                        top = Some(r.clone());
                        at = up;
                    }
                    None => break,
                }
            }
            if at.1 + 1 == self.productions[at.0].rhs.len() {
                continue;
            }
            let own: Vec<&Vec<String>> = self
                .productions
                .iter()
                .filter(|q| q.lhs == *h)
                .map(|q| &q.rhs)
                .collect();
            // `ε`, and alternatives that end with `h` or never name it.
            let shape = own.iter().any(|r| r.is_empty())
                && own.iter().all(|r| {
                    r.iter()
                        .position(|s| s == h)
                        .is_none_or(|at| at + 1 == r.len())
                });
            if !shape {
                continue;
            }
            let after = starts(&self.productions[at.0].rhs[at.1 + 1..]);
            let clash = own.iter().any(|r| {
                let body = r
                    .strip_suffix(std::slice::from_ref(&h.to_string()))
                    .unwrap_or(r);
                !r.is_empty() && starts(body).iter().any(|t| after.contains(t))
            });
            if !clash {
                continue;
            }
            match top {
                None => chosen = Some((h.to_string(), i, k)),
                // The rule at the top of the chain is copied into the one
                // place it is used, beside what follows; the next rounds go
                // on down the chain.
                Some(r) => lift = Some(r),
            }
            break;
        }
        if let Some(a) = lift {
            let (u, k) = once(&a).expect("used once");
            let user = self.productions[u].clone();
            let copies: Vec<Production> = self
                .productions
                .iter()
                .filter(|q| q.lhs == a)
                .map(|q| {
                    let mut rhs = user.rhs[..k].to_vec();
                    rhs.extend(q.rhs.iter().cloned());
                    rhs.extend(user.rhs[k + 1..].iter().cloned());
                    Production {
                        lhs: user.lhs.clone(),
                        rhs,
                    }
                })
                .collect();
            self.productions.splice(u..=u, copies);
            self.productions.retain(|q| q.lhs != a);
            return true;
        }
        let Some((h, i, k)) = chosen else {
            return false;
        };
        let beta = self.productions[i].rhs[k + 1..].to_vec();
        let base = h.split('.').next().unwrap_or(&h).to_string();
        let h2 = self.helper(&base);
        let own: Vec<Vec<String>> = self
            .productions
            .iter()
            .filter(|q| q.lhs == h)
            .map(|q| q.rhs.clone())
            .collect();
        for mut r in own {
            if r.last() == Some(&h) {
                *r.last_mut().expect("it ends with h") = h2.clone();
            } else {
                r.extend(beta.iter().cloned());
            }
            self.push(&h2, r);
        }
        self.productions.retain(|q| q.lhs != h);
        let p = self
            .productions
            .iter_mut()
            .find(|q| q.lhs != h2 && q.rhs.get(k) == Some(&h))
            .expect("the place h was used");
        p.rhs.truncate(k);
        p.rhs.push(h2);
        true
    }

    /// Rules no longer used once copied in are left out.
    fn drop_unreachable(&mut self, start: &str) {
        let mut reached = BTreeSet::from([start.to_string()]);
        let mut todo = vec![start.to_string()];
        while let Some(r) = todo.pop() {
            for p in self.productions.iter().filter(|p| p.lhs == r) {
                for x in &p.rhs {
                    if !self.terminals.contains(x) && reached.insert(x.clone()) {
                        todo.push(x.clone());
                    }
                }
            }
        }
        self.productions.retain(|p| reached.contains(&p.lhs));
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
    /// The rules that derive the empty text.
    pub nullable: BTreeSet<String>,
    /// FIRST of each rule, without the empty text.
    pub first: BTreeMap<String, BTreeSet<String>>,
    /// FOLLOW of each rule; [`END`] is the end of the text.
    pub follow: BTreeMap<String, BTreeSet<String>>,
    /// For each production, by its index: the words that choose it (its
    /// FIRST, and its rule's FOLLOW when it derives the empty text).
    pub lookahead: Vec<BTreeSet<String>>,
}

/// The rules that derive the empty text, and FIRST of each rule (without
/// the empty text), by the usual fixed point.
type FirstSets = (BTreeSet<String>, BTreeMap<String, BTreeSet<String>>);

pub(super) fn first_sets(productions: &[Production], terminals: &BTreeSet<String>) -> FirstSets {
    let mut nullable = BTreeSet::new();
    let mut first: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    loop {
        let mut changed = false;
        for p in productions {
            let mut add = BTreeSet::new();
            let mut empty = true;
            for s in &p.rhs {
                if terminals.contains(s) {
                    add.insert(s.clone());
                    empty = false;
                    break;
                }
                add.extend(first.get(s).into_iter().flatten().cloned());
                if !nullable.contains(s) {
                    empty = false;
                    break;
                }
            }
            let set = first.entry(p.lhs.clone()).or_default();
            let before = set.len();
            set.extend(add);
            changed |= set.len() != before;
            if empty && nullable.insert(p.lhs.clone()) {
                changed = true;
            }
        }
        if !changed {
            return (nullable, first);
        }
    }
}

/// The end of the text in FOLLOW sets and lookaheads.
pub const END: &str = "$";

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
        .insert(END.to_string());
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

    // The words that choose each production.
    let lookahead: Vec<BTreeSet<String>> = g
        .productions
        .iter()
        .map(|p| {
            let f = first_of(&p.rhs, &first);
            let mut l: BTreeSet<String> = f.iter().filter(|x| *x != EMPTY).cloned().collect();
            if f.contains(EMPTY) {
                l.extend(follow.get(p.lhs.as_str()).cloned().unwrap_or_default());
            }
            l
        })
        .collect();
    // Conflicts: two alternatives of a rule whose lookahead sets meet.
    let mut conflicts: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for r in &rules {
        let looks: Vec<&BTreeSet<String>> = g
            .productions
            .iter()
            .zip(&lookahead)
            .filter(|(p, _)| p.lhs == *r)
            .map(|(_, l)| l)
            .collect();
        for (i, a) in looks.iter().enumerate() {
            for b in looks[i + 1..].iter() {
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
        nullable: first
            .iter()
            .filter(|(_, f)| f.contains(EMPTY))
            .map(|(r, _)| r.to_string())
            .collect(),
        first: first
            .iter()
            .map(|(r, f)| {
                (
                    r.to_string(),
                    f.iter().filter(|x| *x != EMPTY).cloned().collect(),
                )
            })
            .collect(),
        follow: follow
            .into_iter()
            .map(|(r, f)| (r.to_string(), f))
            .collect(),
        lookahead,
    }
}

/// Whether rule `n` derives a sequence beginning with itself, by the rules
/// each rule begins with.
fn derives_itself(uses: &BTreeMap<&str, BTreeSet<&str>>, n: &str) -> bool {
    let mut seen = BTreeSet::new();
    let mut todo = vec![n];
    while let Some(r) = todo.pop() {
        for &x in uses.get(r).into_iter().flatten() {
            if x == n {
                return true;
            }
            if seen.insert(x) {
                todo.push(x);
            }
        }
    }
    false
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
        // A list of `a`s followed by an `a`: whether an `a` continues the
        // list is not decided by that word. The list is used in two places,
        // so what follows it is not carried into it.
        let rules = vec![
            (
                "s",
                alt(vec![
                    seq(vec![r("list"), lit("a")]),
                    seq(vec![lit("b"), r("list")]),
                    r("loop"),
                ]),
            ),
            ("list", star(lit("a"))),
            ("loop", seq(vec![lit("x"), r("loop")])),
        ];
        let a = analyse(&bnf("test", &rules));
        assert_eq!(a.useless, ["loop"]);
        assert_eq!(a.conflicts["list.1"], BTreeSet::from(["\"a\"".to_string()]));
    }

    /// Items each beginning with `-`, then a line that also begins with
    /// `-`, directly or through a rule used once (as the states and the
    /// transitions of a state machine): what follows the list is carried
    /// into it, and the word after `-` decides.
    #[test]
    fn what_follows_a_list_is_carried_into_it() {
        let item = || seq(vec![lit("-"), lit("x")]);
        let direct = vec![("s", seq(vec![star(item()), lit("-"), lit("y")]))];
        let through = vec![
            ("s", seq(vec![lit("m"), r("items"), lit("-"), lit("y")])),
            ("items", seq(vec![lit(":"), star(item())])),
        ];
        for rules in [direct, through] {
            let a = analyse(&bnf("test", &rules));
            assert!(a.conflicts.is_empty(), "{:?}", a.conflicts);
        }
    }

    /// Alternatives sharing their first words are joined, and a rule whose
    /// alternatives begin like another alternative is copied in first: the
    /// same language, every choice decided by the next word.
    #[test]
    fn shared_beginnings_are_factored() {
        let rules = vec![
            (
                "s",
                alt(vec![
                    seq(vec![lit("is"), lit("above"), r("LOWER")]),
                    seq(vec![lit("is"), lit("below"), r("LOWER")]),
                    seq(vec![r("accepted"), r("LOWER")]),
                ]),
            ),
            (
                "accepted",
                alt(vec![
                    seq(vec![lit("is"), lit("higher"), lit("than")]),
                    lit("exceeds"),
                ]),
            ),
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
                "s = \"is\" s.2",
                "s = \"exceeds\" LOWER",
                "s.1 = \"above\" LOWER",
                "s.1 = \"below\" LOWER",
                "s.2 = s.1",
                "s.2 = \"higher\" \"than\" LOWER",
            ]
        );
        let a = analyse(&g);
        assert!(a.useless.is_empty() && a.conflicts.is_empty(), "{a:?}");
    }
}
