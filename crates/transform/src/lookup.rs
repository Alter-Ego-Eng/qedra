//! Indexes made once per run, so that a run looks names up at every step
//! instead of searching for them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;

use qed_model::ir::{AttrKind, Attribute, Class, Model, TypeRef};
use qed_model::transformation::Naming;
use serde_json::Value;

use crate::{Run, V};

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

/// The names already written by a naming convention: a transformation asks
/// for one of the same few names again and again (whether it is a reserved
/// word is asked of every word).
#[derive(Default)]
pub(crate) struct Names(RefCell<Map<String, Vec<(Naming, String)>>>);

impl<'a> Run<'a> {
    /// `the snake case of …`: a text by a naming convention; nothing stays
    /// nothing.
    pub(crate) fn named(&self, convention: &Naming, value: V<'a>) -> Result<V<'a>, String> {
        let V::Text(t) = &value else {
            return crate::text::named(convention, value);
        };
        if let Some(known) = self.names.0.borrow().get(t.as_str())
            && let Some((_, s)) = known.iter().find(|(c, _)| c == convention)
        {
            return Ok(V::Text(s.clone()));
        }
        let key = t.clone();
        let made = crate::text::named(convention, value)?;
        if let V::Text(s) = &made {
            let mut names = self.names.0.borrow_mut();
            let known = names.entry(key).or_default();
            known.push((convention.clone(), s.clone()));
        }
        Ok(made)
    }
}

/// Every object within an object, once walked: a transformation looks
/// through the same branch or rule for one class after another.
#[derive(Default)]
pub(crate) struct Inside<'a>(RefCell<HashMap<Object<'a>, All<'a>, BuildHasherDefault<Fnv>>>);

type All<'a> = Rc<Vec<V<'a>>>;

impl<'a> Run<'a> {
    /// Every object contained in a value, at any depth, the value included,
    /// in document order.
    pub(crate) fn within(&self, v: &V<'a>, out: &mut Vec<V<'a>>) -> Result<(), String> {
        match v {
            V::List(items) => {
                for i in items {
                    self.within(i, out)?;
                }
            }
            V::Obj(m, class, fields) => {
                out.push(v.clone());
                let c = self.class(*m, class).expect("an object's class exists");
                for a in self.attrs(*m, c) {
                    if a.kind == AttrKind::Value
                        && matches!(a.r#type, TypeRef::ClassTypeRef { .. })
                        && let Some(x) = fields.get(&a.name)
                    {
                        self.within(&self.field(*m, a, x)?, out)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Index every object that has an id; every object within `root`,
    /// which the refusals then look through.
    pub(crate) fn index(&mut self, root: &V<'a>) -> Result<Vec<V<'a>>, String> {
        let mut all = Vec::new();
        self.within(root, &mut all)?;
        for o in &all {
            let &V::Obj(m, class, fields) = o else {
                continue;
            };
            let Some(Value::String(id)) = fields.get("id") else {
                continue;
            };
            let mut c = self.class(m, class);
            while let Some(x) = c {
                self.ids
                    .entry((m, x.name.as_str()))
                    .or_default()
                    .entry(id.clone())
                    .or_insert(o.clone());
                c = self.superclass(m, x);
            }
        }
        Ok(all)
    }

    /// The objects within a value that are of a class, in document order.
    pub(crate) fn inside(&self, v: &V<'a>, class: &str) -> Result<Vec<V<'a>>, String> {
        let roots = match v {
            V::List(items) => items.as_slice(),
            one => std::slice::from_ref(one),
        };
        let mut out = Vec::new();
        for root in roots {
            for o in self.all_inside(root)?.iter() {
                // An object of that class in its own metamodel: two sources
                // may each have a `Repeat`.
                if let V::Obj(m, c, _) = o
                    && (*c == class || self.class(*m, class).is_some() && self.is_a(*m, c, class))
                {
                    out.push(o.clone());
                }
            }
        }
        Ok(out)
    }

    fn all_inside(&self, root: &V<'a>) -> Result<All<'a>, String> {
        let key = match root {
            V::Obj(m, class, fields) => Some((*m, *class, std::ptr::from_ref(*fields))),
            _ => None,
        };
        if let Some(known) = key.and_then(|k| self.inside.0.borrow().get(&k).cloned()) {
            return Ok(known);
        }
        let mut all = Vec::new();
        self.within(root, &mut all)?;
        let all = Rc::new(all);
        if let Some(k) = key {
            self.inside.0.borrow_mut().insert(k, all.clone());
        }
        Ok(all)
    }
}
