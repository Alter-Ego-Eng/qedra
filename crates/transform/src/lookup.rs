//! Indexes made once per run, so that a run looks names up at every step
//! instead of searching for them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use qed_model::ir::{Attribute, Class, Model};
use serde_json::Value;

use crate::V;

/// FNV-1a: names are short and come from the models themselves, so a
/// cheap hash does better here than the default, which resists inputs
/// chosen to collide.
#[derive(Default)]
pub(crate) struct Fnv(u64);

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = if self.0 == 0 {
            0xcbf2_9ce4_8422_2325
        } else {
            self.0
        };
        for b in bytes {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
}

pub(crate) type Map<K, V> = HashMap<K, V, BuildHasherDefault<Fnv>>;

/// The classes of a metamodel: by name, by id, and the attributes of
/// each, its superclasses' first.
#[derive(Default)]
pub(crate) struct Classes<'a> {
    by_name: Map<&'a str, &'a Class>,
    by_id: Map<&'a str, &'a Class>,
    attrs: Map<&'a str, Vec<&'a Attribute>>,
}

impl<'a> Classes<'a> {
    pub(crate) fn get(&self, name: &str) -> Option<&'a Class> {
        self.by_name.get(name).copied()
    }

    /// The class `c` is a kind of, if any.
    pub(crate) fn superclass(&self, c: &Class) -> Option<&'a Class> {
        self.by_id.get(c.superclass.as_deref()?).copied()
    }

    /// The attributes of `c`, its superclasses' first.
    pub(crate) fn attrs(&self, c: &Class) -> &[&'a Attribute] {
        self.attrs.get(c.id.as_str()).map_or(&[], Vec::as_slice)
    }
}

/// The classes of each metamodel; the first of a name wins, as a search
/// from the start would find.
pub(crate) fn classes<'a>(models: &[&'a Model]) -> Vec<Classes<'a>> {
    models
        .iter()
        .map(|m| {
            let mut index = Classes::default();
            for c in &m.classes {
                index.by_name.entry(c.name.as_str()).or_insert(c);
                index.by_id.entry(c.id.as_str()).or_insert(c);
            }
            for c in &m.classes {
                let mut chain = vec![c];
                let mut x = c;
                while let Some(s) = index.superclass(x) {
                    if chain.len() > m.classes.len() {
                        break;
                    }
                    chain.push(s);
                    x = s;
                }
                let attrs = chain.iter().rev().flat_map(|k| k.attrs.iter()).collect();
                index.attrs.insert(c.id.as_str(), attrs);
            }
            index
        })
        .collect()
}

/// An object of an input: its metamodel, its class and where its fields are
/// (a variant without fields has the class only).
type Object<'a> = (usize, &'a str, *const Value);

/// The attributes the transformation adds, once computed: each depends on
/// its object and the inputs alone, neither of which changes in a run. Only
/// looked up, never walked, so its order decides nothing.
#[derive(Default)]
pub(crate) struct Derived<'a>(RefCell<HashMap<Object<'a>, Computed<'a>, BuildHasherDefault<Fnv>>>);

/// The added attributes of one object, by name.
type Computed<'a> = Vec<(&'a str, V<'a>)>;

impl<'a> Derived<'a> {
    pub(crate) fn get(&self, of: Object<'a>, name: &str) -> Option<V<'a>> {
        let known = self.0.borrow();
        let (_, v) = known.get(&of)?.iter().find(|(n, _)| *n == name)?;
        Some(v.clone())
    }

    pub(crate) fn keep(&self, of: Object<'a>, name: &'a str, v: &V<'a>) {
        let mut known = self.0.borrow_mut();
        known.entry(of).or_default().push((name, v.clone()));
    }
}
