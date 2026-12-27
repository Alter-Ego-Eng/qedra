//! What may follow each rule of a grammar, by the next word: a list goes on
//! while the next word begins an element, unless it is a word that may
//! follow the list.

use std::collections::{BTreeMap, HashMap};

use qed_model::grammar::reading::{Atom, Reading};
use qed_model::grammars::{PrintingGrammar, Term};

/// The next words something may begin with.
pub(super) type First = Vec<Atom>;

pub(super) fn add(to: &mut First, from: &[Atom]) -> bool {
    let before = to.len();
    for a in from {
        if !to.contains(a) {
            to.push(a.clone());
        }
    }
    to.len() > before
}

pub(super) struct Follows<'g> {
    reading: &'g Reading<'g>,
    /// What each term begins with, and whether it may read nothing, by the
    /// address of the term.
    first: HashMap<usize, (First, bool)>,
    pub rules: BTreeMap<&'g str, First>,
}

impl<'g> Follows<'g> {
    pub fn new(g: &'g PrintingGrammar, reading: &'g Reading<'g>) -> Result<Self, (String, String)> {
        let mut f = Follows {
            reading,
            first: HashMap::new(),
            rules: BTreeMap::new(),
        };
        loop {
            let mut grew = false;
            for r in &g.rules {
                let after = f.rules.get(r.name.as_str()).cloned().unwrap_or_default();
                grew |= f.visit(&r.body, &after).map_err(|e| (r.name.clone(), e))?;
            }
            if !grew {
                return Ok(f);
            }
        }
    }

    /// What `t` begins with, and whether it may read nothing.
    pub fn begins(&mut self, t: &'g Term) -> Result<(First, bool), String> {
        let key = std::ptr::from_ref(t) as usize;
        if let Some(known) = self.first.get(&key) {
            return Ok(known.clone());
        }
        let (mut first, mut empty) = (First::new(), false);
        for s in self.reading.sequences(&[t], 1)? {
            match s.first() {
                Some(a) => {
                    add(&mut first, std::slice::from_ref(a));
                }
                None => empty = true,
            }
        }
        self.first.insert(key, (first.clone(), empty));
        Ok((first, empty))
    }

    /// What follows the part `i` of a sequence that `after` follows.
    pub fn after(&mut self, items: &[&'g Term], after: &[Atom]) -> Result<First, String> {
        let mut out = First::new();
        for t in items {
            let (first, empty) = self.begins(t)?;
            add(&mut out, &first);
            if !empty {
                return Ok(out);
            }
        }
        add(&mut out, after);
        Ok(out)
    }

    fn visit(&mut self, t: &'g Term, after: &[Atom]) -> Result<bool, String> {
        Ok(match t {
            Term::RuleRef { rule } => add(self.rules.entry(rule).or_default(), after),
            Term::Sequence { items } => {
                let items: Vec<&Term> = items.iter().collect();
                let mut grew = false;
                for (i, x) in items.iter().enumerate() {
                    let next = self.after(&items[i + 1..], after)?;
                    grew |= self.visit(x, &next)?;
                }
                grew
            }
            Term::Alternatives { options } => {
                let mut grew = false;
                for o in options {
                    grew |= self.visit(o, after)?;
                }
                grew
            }
            Term::Repetition { term } => {
                let mut next = self.begins(term)?.0;
                add(&mut next, after);
                self.visit(term, &next)?
            }
            Term::Optional { term } | Term::Assignment { term, .. } => self.visit(term, after)?,
            _ => false,
        })
    }
}
