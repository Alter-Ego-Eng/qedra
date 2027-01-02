//! The objects facts speak of, read against the model: what does not fit it
//! is a misfit, and its value is then unknown.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use qed_model::ir::{
    AssociationEnd, AttrKind, Attribute, Datum, Expr, Instance, PrimType, TypeRef,
};
use qed_model::library::Misfit;
use qed_model::tuml::names::words;

use crate::facts::{Given, Thing};
use crate::number::{End, Rat, Span};
use crate::program::{Feature, Program, class_of, written_as};
use crate::value::{CauseKey, List, Reason, Val, Why, bounds};

/// How facts are to be read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Reading {
    /// The facts hold every link there is.
    pub closed: bool,
    /// An attribute not given has its initial value, an optional one none,
    /// and a list is empty: what an instance written in a model leaves out.
    pub initial: bool,
}

#[derive(Debug)]
pub(crate) struct Object<'p> {
    pub name: Rc<str>,
    pub class: usize,
    /// The values given, by the identifier of the attribute.
    pub values: HashMap<&'p str, Val<'p>>,
    /// The objects at each far end, by its identifier.
    pub links: HashMap<&'p str, Val<'p>>,
}

/// The objects of the facts, ready to be asked.
#[derive(Debug)]
pub struct World<'p> {
    pub(crate) program: &'p Program,
    pub(crate) objects: Vec<Object<'p>>,
    pub(crate) misfits: Vec<Misfit>,
    reasons: RefCell<Reasons<'p>>,
}

#[derive(Debug, Default)]
struct Reasons<'p> {
    all: Vec<Reason<'p>>,
    /// How many of them are unknown values.
    unknown: usize,
    places: HashMap<Reason<'p>, u32>,
}

/// An object as it was given, before the others are known.
struct Pending {
    name: Rc<str>,
    class: usize,
    typed: bool,
    values: Vec<(String, Given)>,
}

/// What was given at a far end.
struct Link {
    to: Vec<usize>,
    more: Option<Why>,
}

impl<'p> World<'p> {
    /// The objects of facts.
    pub(crate) fn read(program: &'p Program, things: Vec<Thing>, how: Reading) -> World<'p> {
        let mut w = World {
            program,
            objects: Vec::new(),
            misfits: Vec::new(),
            reasons: RefCell::default(),
        };
        let mut pending = Vec::new();
        for t in things {
            w.meet(t, None, &mut pending);
        }
        let mut names: HashMap<Rc<str>, Vec<usize>> = HashMap::new();
        for (i, p) in pending.iter().enumerate() {
            let same = names.entry(p.name.clone()).or_default();
            // A name is an object's among those of its kind.
            let root = |c: usize| program.lineage(c).last().copied();
            if same
                .iter()
                .any(|j| root(pending[*j].class) == root(p.class))
            {
                w.misfit(&p.name, None, "I.Name", "names two objects".into());
            } else {
                same.push(i);
            }
        }
        let mut given: Vec<HashMap<&'p str, Link>> = Vec::new();
        let classes: Vec<usize> = pending.iter().map(|p| p.class).collect();
        let find = |name: &str, class: &str| -> Result<usize, bool> {
            let all = names.get(name).ok_or(false)?;
            all.iter()
                .copied()
                .find(|i| program.conforms(classes[*i], class))
                .ok_or(true)
        };
        for (i, p) in pending.iter().enumerate() {
            let (values, links) = w.fill(i, p, how, &find);
            w.objects.push(Object {
                name: p.name.clone(),
                class: p.class,
                values,
                links: HashMap::new(),
            });
            given.push(links);
        }
        w.link(&given, how);
        w
    }

    /// The instances a model writes, as the gate reads them.
    pub fn of_instances(program: &'p Program, instances: &[Instance]) -> World<'p> {
        let things = instances
            .iter()
            .map(|i| Thing {
                class: Some(i.class.clone()),
                name: Some(i.name.clone()),
                values: i
                    .slots
                    .iter()
                    .map(|s| {
                        // The attribute's name: `House.plotArea`.
                        let name = s.feature.rsplit('.').next().unwrap_or_default();
                        (name.to_string(), datum(&s.value))
                    })
                    .collect(),
                ..Thing::default()
            })
            .collect();
        World::read(
            program,
            things,
            Reading {
                closed: true,
                initial: true,
            },
        )
    }

    pub(crate) fn reason(&self, r: Reason<'p>) -> Why {
        let mut table = self.reasons.borrow_mut();
        if let Some(at) = table.places.get(&r) {
            return Why::One(*at);
        }
        let at = u32::try_from(table.all.len()).unwrap_or(u32::MAX);
        table.unknown += usize::from(r.cause.is_unknown());
        table.all.push(r.clone());
        table.places.insert(r, at);
        Why::One(at)
    }

    pub(crate) fn told(&self, at: u32) -> Option<Reason<'p>> {
        self.reasons.borrow().all.get(at as usize).cloned()
    }

    /// How many unknown values were met so far.
    pub(crate) fn unknown(&self) -> usize {
        self.reasons.borrow().unknown
    }

    fn unknown_for(
        &self,
        cause: CauseKey,
        object: usize,
        feature: &'p str,
        text: impl Into<Rc<str>>,
    ) -> Why {
        self.reason(Reason {
            cause,
            object: Some(object),
            feature: Some(feature),
            text: text.into(),
        })
    }

    fn misfit(&mut self, object: &str, feature: Option<&str>, rule: &str, message: String) {
        self.misfits.push(Misfit {
            object: object.to_string(),
            feature: feature.map(ToString::to_string),
            rule: rule.to_string(),
            message,
        });
    }

    /// Take an object in, after the one that contains it, with those it
    /// contains. Its place, unless its class is not one of the model.
    fn meet(
        &mut self,
        mut t: Thing,
        within: Option<(&str, String)>,
        pending: &mut Vec<Pending>,
    ) -> Option<usize> {
        let program = self.program;
        let name: Rc<str> = match (t.name.take(), &within) {
            (Some(n), _) => n.into(),
            (None, Some((_, at))) => at.as_str().into(),
            (None, None) => format!("#{}", pending.len() + 1).into(),
        };
        for fault in std::mem::take(&mut t.faults) {
            self.misfit(&name, None, "I.Slot", fault);
        }
        let called = t.class.as_deref().or(within.as_ref().map(|(c, _)| *c));
        let Some(called) = called else {
            self.misfit(&name, None, "I.Class", "has no class".into());
            return None;
        };
        // A word of Python is written with a `_`.
        let class = program.class_called(called.trim_end_matches('_'));
        let Some(class) = class.filter(|c| !program.class(*c).r#abstract) else {
            let why = if class.is_some() {
                "is abstract: an object is of one of its kinds"
            } else {
                "is not a class of the model"
            };
            self.misfit(&name, None, "I.Class", format!("{called} {why}"));
            return None;
        };
        let place = pending.len();
        pending.push(Pending {
            name: name.clone(),
            class,
            typed: t.typed,
            values: Vec::new(),
        });
        let mut values = Vec::new();
        for (key, mut g) in t.values {
            let of = program.feature(class, &key).and_then(|f| match f {
                Feature::Attribute(a) => class_of(&a.r#type),
                Feature::End(e) => Some(e.participant.as_str()),
            });
            self.within(&mut g, of, &format!("{name}.{key}"), pending);
            values.push((key, g));
        }
        pending[place].values = values;
        Some(place)
    }

    /// Take in the objects written inside a value: their names stay there.
    fn within(&mut self, g: &mut Given, of: Option<&str>, at: &str, pending: &mut Vec<Pending>) {
        match g {
            Given::Object(t) => {
                let t = std::mem::take(&mut **t);
                let Some(of) = of else {
                    *g = Given::Bad("holds no objects".into());
                    return;
                };
                *g = match self.meet(t, Some((of, at.to_string())), pending) {
                    Some(place) => Given::Text(pending[place].name.to_string()),
                    None => Given::Bad("holds an object of no class it may have".into()),
                };
            }
            Given::List(items) | Given::Unknown { known: items, .. } => {
                for (i, x) in items.iter_mut().enumerate() {
                    self.within(x, of, &format!("{at}[{}]", i + 1), pending);
                }
            }
            _ => {}
        }
    }

    /// The values and the links given to an object.
    #[allow(clippy::type_complexity)]
    fn fill(
        &mut self,
        at: usize,
        p: &Pending,
        how: Reading,
        find: &dyn Fn(&str, &str) -> Result<usize, bool>,
    ) -> (HashMap<&'p str, Val<'p>>, HashMap<&'p str, Link>) {
        let program = self.program;
        let (mut values, mut links) = (HashMap::new(), HashMap::new());
        let mut seen = HashSet::new();
        for (key, g) in &p.values {
            let id = p.typed.then(|| key.strip_suffix("_id")).flatten();
            let feature = program
                .feature(p.class, key)
                .or_else(|| program.feature(p.class, id?));
            let Some(feature) = feature else {
                // What the generated types add to an object.
                if !(p.typed && matches!(key.as_str(), "id" | "state" | "kind")) {
                    let class = &program.class(p.class).name;
                    self.misfit(
                        &p.name,
                        Some(key),
                        "I.Slot",
                        format!("{class} has no attribute or end called \"{key}\""),
                    );
                }
                continue;
            };
            let (id, name) = match feature {
                Feature::Attribute(a) => (a.id.as_str(), a.name.as_str()),
                Feature::End(e) => (e.id.as_str(), e.name.as_str()),
            };
            if !seen.insert(id) {
                self.misfit(
                    &p.name,
                    Some(name),
                    "I.Slot",
                    format!("the {} is given twice", words(name)),
                );
                values.remove(id);
                links.remove(id);
                let why = self.unknown_for(CauseKey::Unfit, at, name, "given twice");
                match feature {
                    Feature::Attribute(a) => {
                        values.insert(id, unknown(a, why, false));
                    }
                    Feature::End(_) => {
                        let more = Some(why);
                        links.insert(id, Link { to: vec![], more });
                    }
                }
                continue;
            }
            match feature {
                Feature::Attribute(a) => {
                    let v = self.attribute(at, a, g, p.typed, find).unwrap_or_else(
                        |(rule, message)| {
                            let why = self.unknown_for(CauseKey::Unfit, at, name, message.clone());
                            self.misfit(&p.name, Some(name), rule, message);
                            unknown(a, why, false)
                        },
                    );
                    values.insert(id, v);
                }
                Feature::End(e) => {
                    let link = self.end(at, e, g, find).unwrap_or_else(|(rule, message)| {
                        let why = self.unknown_for(CauseKey::Unfit, at, name, message.clone());
                        self.misfit(&p.name, Some(name), rule, message);
                        Link {
                            to: vec![],
                            more: Some(why),
                        }
                    });
                    links.insert(id, link);
                }
            }
        }
        for c in program.lineage(p.class) {
            for a in &program.class(*c).attrs {
                if values.contains_key(a.id.as_str()) {
                    continue;
                }
                let v = if how.initial { initial(a) } else { None };
                let v = v.unwrap_or_else(|| {
                    let why = self.unknown_for(CauseKey::NotGiven, at, &a.name, "not given");
                    unknown(a, why, true)
                });
                values.insert(a.id.as_str(), v);
            }
        }
        (values, links)
    }

    fn attribute(
        &self,
        at: usize,
        a: &'p Attribute,
        g: &Given,
        typed: bool,
        find: &dyn Fn(&str, &str) -> Result<usize, bool>,
    ) -> Result<Val<'p>, (&'static str, String)> {
        let what = words(&a.name);
        let say = |r: &'static str, m: String| Err((r, m));
        let hidden = a.sensitivity.is_some();
        let many = a.multiplicity.upper != Some(1);
        let one = |g: &Given| -> Result<Val<'p>, (&'static str, String)> {
            if let Given::Unknown { why, .. } = g {
                let why = self.unknown_for(CauseKey::Unknown, at, &a.name, why.as_str());
                return Ok(unknown(&single(a), why, true));
            }
            if let Given::Within {
                value: about,
                limit,
                percent,
                source,
            } = g
            {
                let about = value(self.program, a, about, typed, find)?;
                let (span, give) = around(a, &about, limit, *percent, typed)?;
                let text = match source.as_str() {
                    "" => give,
                    source => format!("{give}, {source}"),
                };
                let why = self.unknown_for(CauseKey::Uncertain, at, &a.name, text);
                return Ok(Val::within(span, why));
            }
            let v = value(self.program, a, g, typed, find);
            v.map_err(|(rule, message)| {
                let shown = match g {
                    Given::Number(t) if !hidden => format!(", not {t}"),
                    Given::Text(t) if !hidden && t.chars().count() <= 60 => {
                        format!(", not \"{t}\"")
                    }
                    _ => String::new(),
                };
                (rule, format!("{message}{shown}"))
            })
        };
        if let Given::Bad(m) = g {
            return say("I.Type", format!("the {what} {m}"));
        }
        if !many {
            return match g {
                Given::Null if a.multiplicity.lower == 0 => Ok(Val::Absent),
                Given::Null => say(
                    "I.Required",
                    format!("the {what} is not optional: give a value, or say it is unknown"),
                ),
                Given::List(_) => say("I.Type", format!("the {what} is one value, not a list")),
                g => one(g),
            };
        }
        let (items, more) = match g {
            Given::List(items) => (items, None),
            Given::Unknown { why, known } => (
                known,
                Some(self.unknown_for(CauseKey::Unknown, at, &a.name, why.as_str())),
            ),
            _ => return say("I.Type", format!("the {what} is a list")),
        };
        let items: Vec<Val<'p>> = items.iter().map(one).collect::<Result<_, _>>()?;
        let n = items.len() as i64;
        if let Some(m) = a.multiplicity.upper.filter(|m| *m < n) {
            return say(
                "I.Range",
                format!("the {what} holds at most {m} values, not {n}"),
            );
        }
        if more.is_none() && n < a.multiplicity.lower {
            return say(
                "I.Range",
                format!(
                    "the {what} holds at least {} values, not {n}",
                    a.multiplicity.lower
                ),
            );
        }
        Ok(Val::List(Rc::new(List {
            items,
            more,
            least: Some(a.multiplicity.lower),
            most: a.multiplicity.upper,
        })))
    }

    fn end(
        &self,
        at: usize,
        e: &'p AssociationEnd,
        g: &Given,
        find: &dyn Fn(&str, &str) -> Result<usize, bool>,
    ) -> Result<Link, (&'static str, String)> {
        let what = words(&e.name);
        let object = |g: &Given| match g {
            Given::Text(name) => named(find, name, &e.participant)
                .map_err(|(rule, m)| (rule, format!("the {what}: {m}"))),
            Given::Bad(m) => Err(("I.Type", format!("the {what} {m}"))),
            _ => Err((
                "I.Type",
                format!("the {what} names objects of the facts, by their names"),
            )),
        };
        Ok(match g {
            Given::Null => Link {
                to: Vec::new(),
                more: None,
            },
            Given::List(items) => Link {
                to: items.iter().map(object).collect::<Result<_, _>>()?,
                more: None,
            },
            Given::Unknown { why, known } => Link {
                to: known.iter().map(object).collect::<Result<_, _>>()?,
                more: Some(self.unknown_for(CauseKey::Unknown, at, &e.name, why.as_str())),
            },
            g => Link {
                to: vec![object(g)?],
                more: None,
            },
        })
    }

    /// The objects at each end, a link written at either end being one of
    /// both.
    fn link(&mut self, given: &[HashMap<&'p str, Link>], how: Reading) {
        let program = self.program;
        // Who names an object at the other end, and which of those do not
        // know all they name.
        let mut back: HashMap<(usize, &str), Vec<usize>> = HashMap::new();
        let mut open: HashMap<&str, Vec<Why>> = HashMap::new();
        for (from, links) in given.iter().enumerate() {
            // In the order of the model, not of a hash.
            for e in program.ends_of(self.objects[from].class) {
                let Some(link) = links.get(e.id.as_str()) else {
                    continue;
                };
                let Some(near) = program.opposite(&e.id) else {
                    continue;
                };
                for to in &link.to {
                    back.entry((*to, near.id.as_str())).or_default().push(from);
                }
                if let Some(why) = &link.more {
                    open.entry(near.id.as_str()).or_default().push(why.clone());
                }
            }
        }
        for (i, own) in given.iter().enumerate() {
            for e in program.ends_of(self.objects[i].class) {
                let id = e.id.as_str();
                let own = own.get(id);
                let mut seen = HashSet::new();
                let to: Vec<usize> = own
                    .map_or(&[][..], |l| &l.to)
                    .iter()
                    .chain(back.get(&(i, id)).into_iter().flatten())
                    .copied()
                    .filter(|x| seen.insert(*x))
                    .collect();
                let more = match own {
                    Some(l) => l.more.clone(),
                    None if how.closed => open.get(id).map(|whys| Why::all(whys.clone())),
                    None => Some(self.unknown_for(CauseKey::NotGiven, i, &e.name, "not given")),
                };
                let v = self.linked(i, e, to, more);
                self.objects[i].links.insert(id, v);
            }
        }
        for i in 0..self.objects.len() {
            self.owned(i);
        }
    }

    fn linked(
        &mut self,
        at: usize,
        e: &'p AssociationEnd,
        to: Vec<usize>,
        more: Option<Why>,
    ) -> Val<'p> {
        let (n, m) = (to.len() as i64, &e.multiplicity);
        let single = m.upper == Some(1);
        let wrong = if m.upper.is_some_and(|u| n > u) {
            Some(format!("at most {}", m.upper.unwrap_or(0)))
        } else if more.is_none() && n < m.lower {
            Some(format!("at least {}", m.lower))
        } else {
            None
        };
        if let Some(wrong) = wrong {
            let message = format!(
                "the {} is linked to {n} objects, not {wrong}",
                words(&e.name)
            );
            let why = self.unknown_for(CauseKey::Unfit, at, &e.name, message.clone());
            let name = self.objects[at].name.clone();
            self.misfit(&name, Some(&e.name), "I.Multiplicity", message);
            return if single {
                Val::Unknown {
                    why,
                    absent: m.lower == 0,
                }
            } else {
                Val::List(Rc::new(List {
                    items: Vec::new(),
                    more: Some(why),
                    least: Some(m.lower),
                    most: m.upper,
                }))
            };
        }
        if single {
            return match (to.first(), more) {
                (Some(o), _) => Val::Object(*o),
                (None, None) => Val::Absent,
                (None, Some(why)) => Val::Unknown {
                    why,
                    absent: m.lower == 0,
                },
            };
        }
        Val::List(Rc::new(List {
            items: to.into_iter().map(Val::Object).collect(),
            more,
            least: Some(m.lower),
            most: m.upper,
        }))
    }

    /// An object that belongs to one of two owners has one.
    fn owned(&mut self, at: usize) {
        let program = self.program;
        for c in program.lineage(self.objects[at].class) {
            let owners = &program.class(*c).owners;
            if owners.is_empty() {
                continue;
            }
            let (mut has, mut open) = (0, false);
            for e in program.ends_of(*c) {
                if !owners.contains(&e.participant) || e.multiplicity.upper != Some(1) {
                    continue;
                }
                match self.objects[at].links.get(e.id.as_str()) {
                    Some(Val::Object(_)) => has += 1,
                    Some(Val::Unknown { .. }) => open = true,
                    _ => {}
                }
            }
            if has > 1 || (has == 0 && !open) {
                let name = self.objects[at].name.clone();
                self.misfit(
                    &name,
                    None,
                    "I.Owner",
                    format!("belongs to one of {}, not to {has}", owners.join(" and ")),
                );
            }
        }
    }
}

/// An attribute as each item of its list is.
fn single(a: &Attribute) -> Attribute {
    let mut a = a.clone();
    if a.multiplicity.upper != Some(1) {
        a.multiplicity.lower = 1;
        a.multiplicity.upper = Some(1);
    }
    a
}

/// A value of an attribute that is not known: of a list, all of it.
pub(crate) fn unknown<'p>(a: &Attribute, why: Why, fits: bool) -> Val<'p> {
    if a.multiplicity.upper == Some(1) {
        return Val::unknown_of(a, why, fits);
    }
    Val::List(Rc::new(List {
        items: Vec::new(),
        more: Some(why),
        least: Some(a.multiplicity.lower),
        most: a.multiplicity.upper,
    }))
}

fn named(
    find: &dyn Fn(&str, &str) -> Result<usize, bool>,
    name: &str,
    class: &str,
) -> Result<usize, (&'static str, String)> {
    find(name, class).map_err(|other| {
        if other {
            ("I.Type", format!("{name} is no {class}"))
        } else {
            ("I.Object", format!("{name} is not an object of the facts"))
        }
    })
}

/// A value an instance of a model holds, as a fact.
fn datum(d: &Datum) -> Given {
    match d {
        Datum::IntDatum { value } => Given::Number(value.to_string()),
        Datum::DecimalDatum { value } => Given::Number(value.clone()),
        Datum::TextDatum { value } => Given::Text(value.clone()),
        Datum::BoolDatum { value } => Given::Bool(*value),
        Datum::LiteralDatum { literal } => Given::Text(literal.clone()),
        Datum::ObjectDatum { instance } => Given::Text(instance.clone()),
        Datum::ListDatum { items } => Given::List(items.iter().map(datum).collect()),
    }
}

/// The value an attribute has when an object is made; none when a value has
/// to be given.
fn initial<'p>(a: &'p Attribute) -> Option<Val<'p>> {
    if a.multiplicity.upper != Some(1) {
        return Some(Val::List(Rc::new(List {
            items: Vec::new(),
            more: None,
            least: None,
            most: None,
        })));
    }
    match &a.initial {
        Some(Expr::IntLit { value }) => Some(Val::number(Rat::int(*value))),
        Some(Expr::DecimalLit { value }) => Rat::parse(value).map(Val::number),
        Some(Expr::BoolLit { value }) => Some(Val::Bool(*value)),
        Some(Expr::StringLit { value }) => Some(Val::Text(value.as_str().into())),
        Some(Expr::EnumLit { literal }) => Some(Val::Literal(literal)),
        Some(_) => None,
        None if a.multiplicity.lower == 0 => Some(Val::Absent),
        None => None,
    }
}

/// Whether a value may be given for an attribute, or why not.
pub(crate) fn fits(program: &Program, a: &Attribute, g: &Given) -> Result<(), String> {
    let none = |_: &str, _: &str| Err(false);
    let done = match g {
        Given::Within {
            value: about,
            limit,
            percent,
            ..
        } => value(program, a, about, false, &none)
            .and_then(|v| around(a, &v, limit, *percent, false))
            .map(|_| ()),
        g => value(program, a, g, false, &none).map(|_| ()),
    };
    done.map_err(|(_, message)| message)
}

/// One value given for an attribute, or what is wrong with it.
fn value<'p>(
    program: &'p Program,
    a: &'p Attribute,
    g: &Given,
    typed: bool,
    find: &dyn Fn(&str, &str) -> Result<usize, bool>,
) -> Result<Val<'p>, (&'static str, String)> {
    let what = words(&a.name);
    let is = |kind: &str| Err(("I.Type", format!("the {what} is {kind}")));
    match (&a.r#type, g) {
        (TypeRef::ClassTypeRef { target }, Given::Text(name)) => {
            let o = named(find, name, target).map_err(|(r, m)| (r, format!("the {what}: {m}")))?;
            // A reference reads as the identifier of the object it names.
            Ok(if a.kind == AttrKind::Ref {
                Val::Text(name.as_str().into())
            } else {
                Val::Object(o)
            })
        }
        (TypeRef::ClassTypeRef { target }, _) => {
            is(&format!("an object, a {target}, given by its name"))
        }
        (TypeRef::EnumTypeRef { target }, Given::Text(t)) => match program.literal(target, t) {
            Some(l) => Ok(Val::Literal(l)),
            None => is(&format!("one of the values of {target}")),
        },
        (TypeRef::EnumTypeRef { target }, _) => is(&format!("one of the values of {target}")),
        (TypeRef::PrimTypeRef { prim }, g) => match prim {
            PrimType::Bool => match g {
                Given::Bool(b) => Ok(Val::Bool(*b)),
                _ => is("true or false"),
            },
            PrimType::Int | PrimType::Decimal => number(a, prim, g, typed),
            PrimType::String | PrimType::Id => match g {
                Given::Text(t) => text(program, a, t),
                _ => is("a text"),
            },
            PrimType::Moment => match g {
                Given::Text(t) => match moment(t) {
                    Some(key) => Ok(Val::Time(key.into())),
                    None => is("a moment such as 2026-12-24T09:30:00Z"),
                },
                _ => is("a moment such as 2026-12-24T09:30:00Z"),
            },
            PrimType::Date => match g {
                Given::Text(t) if day(t) => Ok(Val::Time(t.as_str().into())),
                _ => is("a date such as 2026-12-24"),
            },
        },
    }
}

fn number<'p>(
    a: &Attribute,
    prim: &PrimType,
    g: &Given,
    typed: bool,
) -> Result<Val<'p>, (&'static str, String)> {
    let what = words(&a.name);
    // A number with decimals may be given as a text, which loses none.
    let decimals = *prim == PrimType::Decimal || a.decimals.is_some();
    let read = match g {
        Given::Number(t) => Rat::parse(t),
        Given::Text(t) if decimals => Rat::parse(t),
        _ => {
            return Err(("I.Type", format!("the {what} is a number")));
        }
    };
    let Some(mut n) = read else {
        return Err((
            "I.Type",
            format!("the {what} is a number of at most 128 bits"),
        ));
    };
    if *prim == PrimType::Int {
        let whole = match a.decimals {
            // The generated types hold a count of the resolution.
            Some(d) if typed => {
                let count = n;
                n = Rat::counts(1, d).and_then(|u| u.mul(count)).unwrap_or(n);
                count
            }
            Some(d) => Rat::counts(1, d)
                .and_then(Rat::inverse)
                .and_then(|u| u.mul(n))
                .unwrap_or(n),
            None => n,
        };
        if whole.whole().is_none() {
            return Err((
                "I.Type",
                match a.decimals {
                    Some(d) if !typed => format!(
                        "the {what} has at most {d} decimal{}",
                        if d == 1 { "" } else { "s" }
                    ),
                    _ => format!("the {what} is a whole number of at most 64 bits"),
                },
            ));
        }
    }
    let Span { lo, hi } = bounds(a);
    let (least, most) = a
        .range
        .as_ref()
        .map_or((false, false), |r| (r.min_excluded, r.max_excluded));
    let at = End::At(n);
    if at < lo || at > hi || (least && at == lo) || (most && at == hi) {
        let range = a.range.as_ref().map(|r| r.text(a.decimals));
        return Err((
            "I.Range",
            format!("the {what} is a number {}", range.unwrap_or_default()),
        ));
    }
    Ok(Val::number(n))
}

/// The numbers a value known within limits may be: those the attribute may be,
/// no further from it than the limit, or than that part of it. And the limit in
/// words.
fn around(
    a: &Attribute,
    about: &Val<'_>,
    limit: &str,
    percent: bool,
    typed: bool,
) -> Result<(Span, String), (&'static str, String)> {
    let what = words(&a.name);
    let wrong = |m: &str| ("I.Type", format!("the {what} {m}"));
    let Val::Num(span, _) = about else {
        return Err(wrong("is no number: only a number is known within limits"));
    };
    let n = span
        .point()
        .ok_or_else(|| wrong("is known within limits of no one number"))?;
    let given = Rat::parse(limit)
        .filter(|w| w.sign() >= 0)
        .ok_or_else(|| wrong("is known within limits that are no number of zero or more"))?;
    let large = || wrong("is known within limits beyond 128 bits");
    let least = if percent {
        let size = if n.sign() < 0 { n.neg() } else { Some(n) };
        size.and_then(|s| s.mul(given)?.mul(Rat::new(1, 100)?))
    } else if let (true, Some(d)) = (typed, a.decimals) {
        // The generated types hold a count of the resolution.
        Rat::counts(1, d).and_then(|u| u.mul(given))
    } else {
        Some(given)
    };
    let by = least.ok_or_else(large)?;
    let ends = by.neg().and_then(|m| Some((n.add(m)?, n.add(by)?)));
    let (lo, hi) = ends.ok_or_else(large)?;
    let may = bounds(a);
    let span = Span {
        lo: End::At(lo).max(may.lo),
        hi: End::At(hi).min(may.hi),
    };
    let give = if percent {
        format!("give or take {} percent", given.text())
    } else {
        format!("give or take {}", by.text())
    };
    Ok((span, give))
}

fn text<'p>(program: &Program, a: &Attribute, t: &str) -> Result<Val<'p>, (&'static str, String)> {
    let what = words(&a.name);
    let n = t.chars().count() as i64;
    if let Some(m) = a.length.filter(|m| n > *m) {
        return Err((
            "I.Range",
            format!("the {what} has at most {m} characters, not {n}"),
        ));
    }
    if let Some(m) = a.minimum_length.filter(|m| n < *m) {
        return Err((
            "I.Range",
            format!("the {what} has at least {m} characters, not {n}"),
        ));
    }
    let format = a.format.as_ref().and_then(|f| program.format(f));
    if let Some(f) = format
        && let Some(p) = &f.pattern
        && !written_as(p, t)
    {
        return Err((
            "I.Range",
            format!("the {what} is not written as a {}", words(&f.name)),
        ));
    }
    Ok(Val::Text(t.into()))
}

/// Whether a text is a day of the calendar: `2026-12-24`.
fn day(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let n = |r: std::ops::Range<usize>| -> Option<u32> {
        let s = t.get(r)?;
        s.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| s.parse().ok())?
    };
    let (Some(y), Some(m), Some(d)) = (n(0..4), n(5..7), n(8..10)) else {
        return false;
    };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return false,
    };
    (1..=days).contains(&d)
}

/// A moment in UTC (`2026-12-24T09:30:00Z`) as a text that is ordered as the
/// moments are: without the zone, and without decimals that say nothing.
fn moment(t: &str) -> Option<String> {
    let t = t.strip_suffix('Z')?;
    let (date, time) = t.split_once('T')?;
    let (clock, part) = time.split_once('.').unwrap_or((time, "0"));
    let b = clock.as_bytes();
    if !day(date) || b.len() != 8 || b[2] != b':' || b[5] != b':' {
        return None;
    }
    for (r, most) in [(0..2, 23), (3..5, 59), (6..8, 59)] {
        let s = clock.get(r)?;
        if !s.bytes().all(|b| b.is_ascii_digit()) || s.parse::<u32>().ok()? > most {
            return None;
        }
    }
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = part.trim_end_matches('0');
    Some(if part.is_empty() {
        format!("{date}T{clock}")
    } else {
        format!("{date}T{clock}.{part}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_ordered_as_texts() {
        let m = |t| moment(t).unwrap_or_else(|| panic!("{t}"));
        assert!(m("2026-12-24T09:30:00Z") < m("2026-12-24T09:30:00.5Z"));
        assert!(m("2026-12-24T09:30:00.5Z") < m("2026-12-24T09:30:01Z"));
        assert_eq!(m("2026-12-24T09:30:00.50Z"), m("2026-12-24T09:30:00.5Z"));
        for t in [
            "2026-02-29T00:00:00Z",
            "2026-12-24T24:00:00Z",
            "2026-12-24T09:30:00",
            "2026-12-24T09:30:00+01:00",
            "2026-12-24",
        ] {
            assert_eq!(moment(t), None, "{t}");
        }
        assert!(day("2024-02-29") && !day("2100-02-29") && !day("2026-13-01"));
    }
}
