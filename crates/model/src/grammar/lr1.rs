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
    let terminals: BTreeSet<&str> = g.terminals.iter().map(String::as_str).collect();
    let terminal = |s: &str| terminals.contains(s);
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
    // Whether a state is in `todo`: looked up, not searched for.
    let mut queued = vec![true];
    while let Some(s) = todo.pop() {
        queued[s] = false;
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
                    if grew && !queued[t] {
                        queued[t] = true;
                        todo.push(t);
                    }
                    t
                }
                None => {
                    let t = kernels.len();
                    kernels.push(kernel);
                    by_core.insert(core, t);
                    queued.push(true);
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
    // Where no item of state 0 has the start after its dot (the start is
    // used nowhere), the start leads to a state of its own with no items,
    // as Englib's certificates want: the text is accepted there.
    if !states[0].goto.contains_key(&g.start) {
        states.push(State {
            items: BTreeMap::new(),
            goto: BTreeMap::new(),
        });
        let t = states.len() - 1;
        states[0].goto.insert(g.start.clone(), t);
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

/// Reads `tokens` (terminal names, `"word"` quoted) with an automaton
/// without conflicts: `Ok` if they are a text of `g`, else the position of
/// the first token it cannot read (`tokens.len()` for the end). A
/// lowercase word of the grammar that cannot be read where it stands is
/// read as a word of the class `words` (`LOWER`), as qed's parsers read a
/// reserved word inside a name.
pub fn read(
    g: &BnfGrammar,
    m: &Automaton,
    tokens: &[String],
    words: Option<&str>,
) -> Result<(), usize> {
    let accept = m.states[0].goto.get(&g.start).copied();
    let mut stack = vec![0usize];
    let mut at = 0;
    loop {
        let state = *stack.last().expect("the stack holds state 0");
        let mut look = tokens.get(at).map_or(END, String::as_str);
        let lowercase = look.len() > 2
            && look.starts_with('"')
            && look[1..look.len() - 1]
                .chars()
                .all(|c| c.is_ascii_lowercase());
        if let Some(w) = words.filter(|_| lowercase) {
            let readable = |t: &str| {
                m.states[state].goto.contains_key(t)
                    || m.states[state]
                        .items
                        .iter()
                        .any(|((p, dot), la)| *dot == g.productions[*p].rhs.len() && la.contains(t))
            };
            if !readable(look) && readable(w) {
                look = w;
            }
        }
        if look == END && Some(state) == accept && stack.len() == 2 {
            return Ok(());
        }
        let shift = m.states[state].goto.get(look).filter(|_| look != END);
        if let Some(&next) = shift {
            stack.push(next);
            at += 1;
            continue;
        }
        let reduce = m.states[state]
            .items
            .iter()
            .find(|((p, dot), la)| *dot == g.productions[*p].rhs.len() && la.contains(look));
        let Some((&(p, _), _)) = reduce else {
            return Err(at);
        };
        let n = g.productions[p].rhs.len();
        stack.truncate(stack.len() - n);
        let top = *stack.last().expect("the stack holds state 0");
        match m.states[top].goto.get(&g.productions[p].lhs) {
            Some(&next) => stack.push(next),
            None => return Err(at),
        }
    }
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

/// Whether `m`, an automaton of `g`, reads `text` (for tests). qed's
/// parsers read a reserved word as part of a name where the words after it
/// say so (`the constant is`, not `the constant case of`; `An Operation`, a
/// class): where reading stops, a word of the grammar there or a few
/// before is read as a name word (`LOWER`) or a class (`UPPER`), the one
/// that lets reading go furthest.
#[cfg(test)]
pub(crate) fn reads(g: &BnfGrammar, m: &Automaton, text: &str) -> Result<(), String> {
    let mut t = tokens(text, &g.terminals);
    let mut result = read(g, m, &t, Some("LOWER"));
    let word =
        |w: &String| w.len() > 2 && w[1..w.len() - 1].chars().all(|c| c.is_ascii_alphabetic());
    for _ in 0..1000 {
        let Err(at) = result else { break };
        // The words of the grammar there or a few before: the one whose
        // reading as a name gets furthest is kept.
        let mut further: Option<(Vec<String>, Result<(), usize>)> = None;
        let reach = |r: &Result<(), usize>| r.map_or_else(|b| b, |()| usize::MAX);
        for j in (at.saturating_sub(8)..(at + 1).min(t.len())).rev() {
            if !t[j].starts_with('"') || !word(&t[j]) {
                continue;
            }
            let capital = t[j][1..].starts_with(|c: char| c.is_ascii_uppercase());
            let mut u = t.clone();
            u[j] = if capital { "UPPER" } else { "LOWER" }.to_string();
            let r = read(g, m, &u, Some("LOWER"));
            if reach(&r) > further.as_ref().map_or(at, |(_, b)| reach(b)) {
                further = Some((u, r));
            }
        }
        let Some((u, r)) = further else { break };
        (t, result) = (u, r);
    }
    result.map_err(|at| {
        let from = at.saturating_sub(12);
        format!(
            "not read at token {at}: … {} ⟨{}⟩",
            t[from..at].join(" "),
            t.get(at).map_or("end", String::as_str)
        )
    })
}

#[cfg(test)]
/// The words of a text of qed's, as the plain BNF names them: a
/// word of the grammar quoted, else the class of the word.
fn tokens(text: &str, terminals: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with('>') {
            out.push("DESCLINE".to_string());
            continue;
        }
        let mut chars = line.chars().peekable();
        while let Some(&c) = chars.peek() {
            if c.is_whitespace() {
                chars.next();
            } else if c == '"' {
                chars.next();
                let mut escaped = false;
                for d in chars.by_ref() {
                    if !escaped && d == '"' {
                        break;
                    }
                    escaped = !escaped && d == '\\';
                }
                out.push("STRING".to_string());
            } else if c.is_ascii_alphanumeric() {
                let mut w = String::new();
                while let Some(&d) = chars.peek() {
                    if d.is_ascii_alphanumeric()
                        || (d == '.' && w.chars().all(|x| x.is_ascii_digit()) && !w.is_empty())
                    {
                        w.push(d);
                        chars.next();
                    } else {
                        break;
                    }
                }
                // A number's point is a full stop unless digits follow.
                if w.ends_with('.') {
                    w.pop();
                    out.push(class(&w, terminals));
                    out.push("\".\"".to_string());
                } else {
                    out.push(class(&w, terminals));
                }
            } else {
                chars.next();
                out.push(format!("\"{c}\""));
            }
        }
    }
    out
}

#[cfg(test)]
fn class(w: &str, terminals: &[String]) -> String {
    let quoted = format!("\"{w}\"");
    if terminals.contains(&quoted) {
        quoted
    } else if w.starts_with(|c: char| c.is_ascii_digit()) {
        "NUMBER".to_string()
    } else if w.starts_with(|c: char| c.is_ascii_uppercase()) {
        "UPPER".to_string()
    } else {
        "LOWER".to_string()
    }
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

    /// State 0 has a transition on the start, as Englib's certificates
    /// want, even where no item has the start after its dot: it leads to
    /// a state with no items, where the end is accepted.
    #[test]
    fn the_start_leads_from_state_0_to_the_accepting_state() {
        let rules = vec![("s", seq(vec![lit("x"), lit(".")]))];
        let g = bnf(&from_rules("test", &rules));
        let m = automaton(&g, &analyse(&g));
        let accept = m.states[0].goto[&g.start];
        assert!(m.states[accept].items.is_empty());
        assert!(m.states[accept].goto.is_empty());
        let tokens = ["\"x\"".to_string(), "\".\"".to_string()];
        assert_eq!(read(&g, &m, &tokens, None), Ok(()));
        assert_eq!(read(&g, &m, &tokens[..1], None), Err(1));
    }

    /// The grammar of transformations, refined so that each text has one
    /// derivation, reads every transformation of qed's: it says what the
    /// parser reads, no less.
    #[test]
    fn the_transformation_grammar_reads_qed_s_transformations() {
        use crate::grammar::{Start, rules};
        let g = bnf(&from_rules(
            "transformation",
            &rules(Start::Transformation, None),
        ));
        let a = analyse(&g);
        let m = automaton(&g, &a);
        assert!(
            m.conflicts.is_empty(),
            "{:?}",
            &m.conflicts[..3.min(m.conflicts.len())]
        );
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../model/transformations");
        let mut read_files = 0;
        let mut unread = Vec::new();
        for entry in std::fs::read_dir(dir).expect("model/transformations") {
            let path = entry.expect("an entry").path();
            let text = std::fs::read_to_string(&path).expect("a transformation");
            if let Err(e) = reads(&g, &m, &text) {
                unread.push(format!("{}: {e}", path.display()));
            }
            read_files += 1;
        }
        assert!(unread.is_empty(), "{}", unread.join("\n"));
        assert!(read_files >= 7);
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
