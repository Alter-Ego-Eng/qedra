//! The text of a merged model, in the words of whoever wrote each part. The
//! parts are found where the parser read them, never by where a canonical
//! print would put them; the canonical print only says whether two texts
//! mean the same.

use std::collections::{BTreeMap, BTreeSet};

use super::three::sequence;
use crate::ir::Model;
use crate::tuml::cut::{self, Cut};
use crate::tuml::names::{camel, transition_id};
use crate::tuml::syntax::Decl;
use crate::tuml::{parse_with, print};

/// What a model says, declaration by declaration, whatever their order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Meaning {
    pub header: String,
    pub blocks: BTreeMap<String, String>,
}

impl Meaning {
    pub fn of(model: &Model) -> Option<Meaning> {
        let cut = Cut::of(&print(model).ok()?).ok()?;
        Some(Meaning {
            header: cut.header.trim_end().to_string(),
            blocks: cut
                .decls
                .iter()
                .map(|(_, k, t)| (k.clone(), t.trim_end().to_string()))
                .collect(),
        })
    }

    /// Whether the text says this.
    pub fn of_text(&self, text: &str, used: &[Model]) -> bool {
        let read = parse_with(text, used).ok();
        read.and_then(|m| Meaning::of(&m)).as_ref() == Some(self)
    }
}

/// A declaration of a merged text: as it would be printed, and as somebody
/// wrote it.
#[derive(Debug, Clone)]
pub(super) struct Block {
    pub printed: String,
    pub written: Option<String>,
}

/// The blocks as one text that `means` what it must, each as written where
/// that can be, printed otherwise; `None` when even the prints do not.
pub(super) fn settle(
    header: &str,
    blocks: &[Block],
    means: impl Fn(&str) -> bool,
) -> Option<String> {
    let head = (spaced(header), false);
    let text = |written: &BTreeSet<usize>| {
        let mut all = vec![head.clone()];
        all.extend(blocks.iter().enumerate().map(|(i, b)| match &b.written {
            Some(w) if written.contains(&i) => (spaced(w), false),
            _ => (spaced(&b.printed), false),
        }));
        cut::joined(&all)
    };
    let mut written: BTreeSet<usize> = (0..blocks.len()).collect();
    if means(&text(&written)) {
        return Some(text(&written));
    }
    // Which words do not read here: halves are tried, then their halves.
    written.clear();
    if !means(&text(&written)) {
        return None;
    }
    let mut open = vec![(0, blocks.len())];
    while let Some((a, b)) = open.pop() {
        let with: BTreeSet<usize> = written.iter().copied().chain(a..b).collect();
        if means(&text(&with)) {
            written = with;
        } else if b - a > 1 {
            let mid = a.midpoint(b);
            open.extend([(mid, b), (a, mid)]);
        }
    }
    Some(text(&written))
}

/// A block with the blank lines written after it, one at least.
fn spaced(block: &str) -> String {
    let body = block.trim_end();
    // As written; a block without lines after it is a print, or was the last.
    let gap = match block[body.len()..].matches('\n').count() {
        0 => 2,
        n => n,
    };
    format!("{body}{}", "\n".repeat(gap))
}

/// A side of a merge: what it says, and as it is written.
pub(super) struct Side<'a> {
    pub meaning: Meaning,
    pub cut: &'a Cut,
}

/// The words that say `printed`, among those of the sides that mean the same:
/// where both do and one is as the base has it, the other's; otherwise the
/// first in the order of texts, so that no side comes first.
fn pick(
    printed: &str,
    base: Option<(&str, &str)>,
    sides: [Option<(&str, &str)>; 2],
) -> Option<String> {
    let mut of: Vec<&str> = sides
        .into_iter()
        .flatten()
        .filter(|(p, _)| p.trim_end() == printed.trim_end())
        .map(|(_, w)| w)
        .collect();
    if let [a, b] = of[..]
        && let Some((_, w)) = base
        && a.trim_end() != b.trim_end()
    {
        of.retain(|x| x.trim_end() != w.trim_end());
    }
    of.into_iter().min().map(str::to_string)
}

/// The parts of a declaration by what they declare, each its sentence and
/// its description, in order; `None` when they are not on lines of their own.
fn members(block: &str) -> Option<Vec<(String, String)>> {
    let text = format!("Model M, version 1.\n\n{}\n", block.trim_end());
    let cut = Cut::of(&text).ok()?;
    let [(decl, ..)] = cut.decls.as_slice() else {
        return None;
    };
    let mut starts: Vec<(usize, String)> = match decl {
        Decl::Class { attrs, .. } => attrs
            .iter()
            .map(|a| (a.name.pos.line as usize, camel(&a.name.words)))
            .collect(),
        Decl::Enum { literals, .. } => literals
            .iter()
            .map(|l| (l.name.pos.line as usize, l.name.text.clone()))
            .collect(),
        Decl::Instance(i) => i
            .slots
            .iter()
            .map(|s| (s.name.pos.line as usize, camel(&s.name.words)))
            .collect(),
        Decl::StateMachine {
            states,
            actions,
            transitions,
            ..
        } => {
            // `- states:` and `- inside Running:`, on the line of the first
            // of their states or on the line before a list of them.
            let mut groups: Vec<(usize, String)> = Vec::new();
            for s in states {
                let head = match &s.container {
                    None => "states:".to_string(),
                    Some(c) => format!("inside {}:", c.text),
                };
                if groups.iter().any(|g| g.1 == head) {
                    continue;
                }
                let first = s.name.pos.line as usize;
                let own = text.lines().nth(first - 1)?.contains(&head);
                groups.push((if own { first } else { first - 1 }, head));
            }
            let of = transitions.iter().map(|t| {
                let event = camel(&t.event.words);
                let id = transition_id("", &t.source.text, &t.target.text, &event, t.way());
                (t.pos.line as usize, id)
            });
            let does = actions.iter().map(|a| (a.pos.line as usize, a.words()));
            groups.into_iter().chain(does).chain(of).collect()
        }
        _ => return None,
    };
    starts.sort();
    if starts.first().is_none_or(|s| s.0 <= 3) || starts.windows(2).any(|w| w[0].0 == w[1].0) {
        return None;
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut push = |key: &str, from: usize, to: usize| {
        let lines = &lines[from - 1..to - 1];
        let described = lines
            .iter()
            .position(|l| !key.ends_with(':') && l.trim_start().starts_with('>'))
            .unwrap_or(lines.len());
        out.push((key.to_string(), lines[..described].join("\n")));
        out.push((format!("{key} >"), lines[described..].join("\n")));
    };
    push("", 3, starts[0].0);
    for (i, (line, key)) in starts.iter().enumerate() {
        let next = starts.get(i + 1).map_or(lines.len() + 1, |s| s.0);
        push(key, *line, next);
    }
    Some(out)
}

/// A declaration both sides changed, its parts each in the words of the
/// side that wrote it.
fn woven(
    printed: &str,
    base: Option<(&str, &str)>,
    sides: [Option<(&str, &str)>; 2],
) -> Option<String> {
    let of = |s: Option<(&str, &str)>| -> Option<[BTreeMap<String, String>; 2]> {
        let (p, w) = s?;
        Some([members(p)?, members(w)?].map(|m| m.into_iter().collect()))
    };
    let (base, sides) = (of(base), sides.map(of));
    let at = |s: &'_ Option<[BTreeMap<String, String>; 2]>, k: &str| {
        let [p, w] = s.as_ref()?;
        Some((p.get(k)?.clone(), w.get(k)?.clone()))
    };
    let mut out = Vec::new();
    for (k, printed) in members(printed)? {
        let (b, s) = (at(&base, &k), [at(&sides[0], &k), at(&sides[1], &k)]);
        fn both(x: &Option<(String, String)>) -> Option<(&str, &str)> {
            x.as_ref().map(|(p, w)| (p.as_str(), w.as_str()))
        }
        let text = pick(&printed, both(&b), [both(&s[0]), both(&s[1])]).unwrap_or(printed);
        if !text.trim().is_empty() {
            out.push(text.trim_end().to_string());
        }
    }
    Some(out.join("\n"))
}

/// The text of the merged model `meaning` in the words of its writers. A
/// declaration in `open` is a conflict: both sides are given, between the marks
/// Git uses, which no model reads.
pub(super) fn text(
    meaning: &Meaning,
    [base, ours, theirs]: [&Side<'_>; 3],
    open: &BTreeSet<String>,
    shown: &[BTreeMap<String, String>; 2],
    used: &[Model],
) -> Option<String> {
    let keys = |s: &Side<'_>| -> Vec<String> {
        let mut seen = BTreeSet::new();
        let all = s.cut.decls.iter().map(|(_, k, _)| k.clone());
        all.filter(|k| seen.insert(k.clone())).collect()
    };
    let written = |s: &Side<'_>| -> BTreeMap<String, String> {
        let all = s.cut.decls.iter().rev();
        all.enumerate()
            .map(|(i, (_, k, t))| {
                // The last one of a text has no lines after it to keep.
                let t = if i == 0 { t.trim_end() } else { t };
                (k.clone(), t.to_string())
            })
            .collect()
    };
    let lists = [keys(base), keys(ours), keys(theirs)];
    let words = [written(base), written(ours), written(theirs)];
    let there: Vec<String> = {
        let all: BTreeSet<&String> = lists.iter().flatten().collect();
        let all = all.into_iter();
        all.filter(|k| meaning.blocks.contains_key(*k) || open.contains(*k))
            .cloned()
            .collect()
    };
    let (order, _) = sequence(&lists[0], &lists[1], &lists[2], &there);
    let sides = [base, ours, theirs];
    let said = |i: usize, k: &str| -> Option<(&str, &str)> {
        Some((sides[i].meaning.blocks.get(k)?, words[i].get(k)?))
    };
    let mut blocks = Vec::new();
    for k in order
        .iter()
        .filter(|k| !open.contains(*k) || open.is_empty())
    {
        let printed = &meaning.blocks[k];
        let (b, s) = (said(0, k), [said(1, k), said(2, k)]);
        blocks.push(Block {
            printed: printed.clone(),
            written: pick(printed, b, s).or_else(|| woven(printed, b, s)),
        });
    }
    let header = {
        let of = |s: &Side<'_>| (s.meaning.header.clone(), s.cut.header.clone());
        let [b, o, t] = sides.map(of);
        fn both(x: &(String, String)) -> Option<(&str, &str)> {
            Some((x.0.as_str(), x.1.as_str()))
        }
        pick(&meaning.header, both(&b), [both(&o), both(&t)])
            .unwrap_or_else(|| meaning.header.clone())
    };
    if open.is_empty() {
        return settle(&header, &blocks, |t| meaning.of_text(t, used));
    }
    let mut blocks = blocks.into_iter();
    let mut all = vec![(spaced(&header), false)];
    for k in &order {
        if open.contains(k) {
            let side = |i: usize| {
                let t = shown[i - 1].get(k).map(|t| t.trim_end());
                t.map(|t| format!("{t}\n")).unwrap_or_default()
            };
            let (ours, theirs) = (side(1), side(2));
            all.push((
                format!("<<<<<<< ours\n{ours}=======\n{theirs}>>>>>>> theirs\n\n"),
                false,
            ));
        } else if let Some(b) = blocks.next() {
            all.push((spaced(&b.written.unwrap_or(b.printed)), false));
        }
    }
    Some(cut::joined(&all))
}
