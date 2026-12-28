//! Which record refers to which: found by identifier in a table of four
//! bytes for each, and the other way round once asked.

use std::collections::BTreeSet;

use super::{Document, Entry, OPAQUE, Reference};

/// The records by their identifiers: a table with open addressing, half
/// empty, of positions among the records.
#[derive(Debug, Clone, Default)]
pub(super) struct Ids {
    table: Vec<u32>,
    /// The records whose identifier another before them has, and those
    /// identifiers.
    pub doubled: Vec<u32>,
    names: BTreeSet<String>,
}

const EMPTY: u32 = u32::MAX;

fn id_of<'t>(text: &'t str, e: &Entry) -> &'t str {
    &text[e.id as usize..e.id as usize + usize::from(e.id_size)]
}

/// FNV-1a: the same on every machine.
fn hash(id: &str) -> usize {
    let h = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    (h ^ (h >> 32)) as usize
}

impl Ids {
    /// The table, and the records that take the identifier of another.
    pub fn new(text: &str, entries: &[Entry]) -> Ids {
        let named = entries.iter().filter(|e| e.id_size > 0).count();
        if named == 0 {
            return Ids::default();
        }
        let mut table = vec![EMPTY; (named * 2).next_power_of_two()];
        let (mut doubled, mut names) = (Vec::new(), BTreeSet::new());
        for (i, e) in entries.iter().enumerate().filter(|(_, e)| e.id_size > 0) {
            let id = id_of(text, e);
            let mut at = hash(id) & (table.len() - 1);
            loop {
                match table[at] {
                    EMPTY => {
                        table[at] = i as u32;
                        break;
                    }
                    other if id_of(text, &entries[other as usize]) == id => {
                        doubled.push(i as u32);
                        names.insert(id.to_string());
                        break;
                    }
                    _ => at = (at + 1) & (table.len() - 1),
                }
            }
        }
        Ids {
            table,
            doubled,
            names,
        }
    }

    pub fn is_doubled(&self, id: &str) -> bool {
        self.names.contains(id)
    }

    pub fn find(&self, text: &str, entries: &[Entry], id: &str) -> Option<usize> {
        if self.table.is_empty() || self.is_doubled(id) {
            return None;
        }
        let mut at = hash(id) & (self.table.len() - 1);
        while self.table[at] != EMPTY {
            let r = self.table[at] as usize;
            if id_of(text, &entries[r]) == id {
                return Some(r);
            }
            at = (at + 1) & (self.table.len() - 1);
        }
        None
    }
}

/// The references to each record: `from[starts[r]..starts[r + 1]]` are those
/// to `r`, by position among the references.
#[derive(Debug, Clone)]
pub(super) struct Referrers {
    starts: Vec<u32>,
    from: Vec<u32>,
}

/// A record that refers to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Referrer<'d> {
    pub record: usize,
    /// The attribute that refers (`Kit.parts`); none within a part of the
    /// record that the metamodel does not describe.
    pub through: Option<&'d str>,
}

/// A reference that finds no record it may refer to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dangling {
    pub record: usize,
    pub id: String,
    /// The class of the record it finds, when it is not one it may refer to.
    pub found: Option<String>,
    /// From 1.
    pub line: u32,
    pub column: u32,
}

impl Document {
    /// The references of a record, by their positions.
    pub(super) fn of_record(&self, record: usize) -> std::ops::Range<usize> {
        let end = self
            .entries
            .get(record + 1)
            .map_or(self.references.len(), |e| e.references as usize);
        self.entries[record].references as usize..end
    }

    /// The identifiers a record refers to, in the order it is written, those
    /// in a part the metamodel does not describe too.
    pub fn refers_to(&self, record: usize) -> impl Iterator<Item = &str> {
        self.of_record(record).map(|r| self.reference_text(r))
    }

    pub(super) fn reference_text(&self, reference: usize) -> &str {
        self.text_of(&self.references[reference])
    }

    pub(super) fn text_of(&self, r: &Reference) -> &str {
        &self.text[r.at as usize..r.at as usize + usize::from(r.size)]
    }

    fn referrers_index(&self) -> &Referrers {
        self.referrers.get_or_init(|| {
            let to: Vec<u32> = (0..self.references.len())
                .map(|r| {
                    self.find(self.reference_text(r))
                        .map_or(EMPTY, |r| r as u32)
                })
                .collect();
            let mut starts = vec![0u32; self.entries.len() + 1];
            for t in to.iter().filter(|t| **t != EMPTY) {
                starts[*t as usize + 1] += 1;
            }
            for i in 1..starts.len() {
                starts[i] += starts[i - 1];
            }
            let mut next = starts.clone();
            let mut from = vec![0; starts.last().copied().unwrap_or_default() as usize];
            for (r, t) in to.iter().enumerate().filter(|(_, t)| **t != EMPTY) {
                let at = &mut next[*t as usize];
                from[*at as usize] = r as u32;
                *at += 1;
            }
            Referrers { starts, from }
        })
    }

    /// The record that holds a reference.
    fn holder(&self, reference: u32) -> usize {
        self.entries.partition_point(|e| e.references <= reference) - 1
    }

    /// Who refers to a record, in the order of the text, once for each
    /// reference: a record that is shared is copied before it is changed for
    /// one of them.
    pub fn referrers(&self, record: usize) -> Vec<Referrer<'_>> {
        self.referring(record)
            .into_iter()
            .map(|(record, attribute)| Referrer {
                record,
                through: self.through(attribute),
            })
            .collect()
    }

    /// The records that refer to `record`, each with the attribute.
    pub(super) fn referring(&self, record: usize) -> Vec<(usize, u16)> {
        let index = self.referrers_index();
        index.from[index.starts[record] as usize..index.starts[record + 1] as usize]
            .iter()
            .map(|r| (self.holder(*r), self.references[*r as usize].attribute))
            .collect()
    }

    pub(super) fn through(&self, attribute: u16) -> Option<&str> {
        (attribute != OPAQUE).then(|| self.reader.fields[usize::from(attribute)].element.as_str())
    }

    /// Whether a reference by `attribute` may be to a record of `class`.
    pub(super) fn may_refer(&self, attribute: u16, class: u16) -> bool {
        use super::compile::Holds;
        match (attribute != OPAQUE).then(|| self.reader.fields[usize::from(attribute)].holds) {
            Some(Holds::Reference(of)) => self.reader.is_a(class, of),
            _ => true,
        }
    }

    /// The references that find no record they may refer to, `most` of them
    /// at most, and how many there are. A file may have some and be used all
    /// the same: they are told, and refuse nothing.
    pub fn dangling(&self, most: usize) -> (Vec<Dangling>, usize) {
        let (mut out, mut all) = (Vec::new(), 0);
        for (r, reference) in self.references.iter().enumerate() {
            let id = self.reference_text(r);
            let found = self.find(id);
            if found.is_some_and(|f| self.may_refer(reference.attribute, self.entries[f].class)) {
                continue;
            }
            all += 1;
            if out.len() < most {
                let (line, column) = super::place(&self.text, reference.at as usize);
                out.push(Dangling {
                    record: self.holder(r as u32),
                    id: id.to_string(),
                    found: found.map(|f| self.class(f).to_string()),
                    line,
                    column,
                });
            }
        }
        (out, all)
    }
}
