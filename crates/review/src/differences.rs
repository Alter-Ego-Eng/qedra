//! What a change says otherwise of an element, one thing at a time: a bound
//! of a range, a comparison of a condition, a default value, each as it was
//! and as it is, with its unit. A program says a change in its own words from
//! these (`Difference` of `model/self/library.tuml`) and reads no text.
//!
//! What differs is found by the metamodel's properties
//! (`qed_model::merging::altered`), so nothing changes without being told: a
//! property with no words of its own here is told by the words of the
//! element's sentence that differ.

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use qed_model::comparisons::{comparison, opposite};
use qed_model::instances::Datum;
use qed_model::ir::{
    Assignment, Attribute, BinaryOp, Derived, Expr, Model, Multiplicity, Operation, Parameter,
    Range, Sensitivity, TypeRef, UnaryOp, Unit,
};
use qed_model::library::{Difference, Relation, Stated, Strictness};
use qed_model::merging::{self, Altered};
use qed_model::tuml::names::{duration_words, last_segment, words};
use qed_model::tuml::{self, Element, ElementKind, PrintError};
use qed_model::units::{self, Declared};
use serde_json::Value;

use crate::changes::{Comparison, Item, Kind, differing};

/// What a unit is looked up in: a model and those it uses.
#[derive(Default)]
struct Names<'m> {
    attributes: HashMap<&'m str, &'m Attribute>,
    derived: HashMap<&'m str, &'m Derived>,
    operations: HashMap<&'m str, &'m Operation>,
}

impl<'m> Names<'m> {
    fn of(model: &'m Model, used: &'m [Model]) -> Names<'m> {
        let all = || std::iter::once(model).chain(used);
        let classes = || all().flat_map(|m| &m.classes);
        Names {
            attributes: classes()
                .flat_map(|c| &c.attrs)
                .map(|a| (a.id.as_str(), a))
                .collect(),
            derived: classes()
                .flat_map(|c| &c.derived)
                .map(|d| (d.id.as_str(), d))
                .collect(),
            operations: all()
                .flat_map(|m| &m.operations)
                .map(|o| (o.id.as_str(), o))
                .collect(),
        }
    }
}

impl Declared for Names<'_> {
    fn attribute(&self, id: &str) -> Option<&Attribute> {
        self.attributes.get(id).copied()
    }
    fn derived(&self, id: &str) -> Option<&Derived> {
        self.derived.get(id).copied()
    }
    fn operation(&self, id: &str) -> Option<&Operation> {
        self.operations.get(id).copied()
    }
}

/// The names in scope of a condition, each with the unit of what it holds.
type Scope = Vec<(String, Option<Unit>)>;

/// One state of the model, and the parameters a condition of it may read.
#[derive(Default)]
struct Side<'m> {
    model: Option<&'m Model>,
    names: Rc<Names<'m>>,
    scope: Scope,
}

impl Side<'_> {
    fn unit(&self, e: &Expr) -> Option<String> {
        // A literal with a unit is in that one (`3 metres`).
        units::name_of(e, &*self.names, &|name| {
            let found = self.scope.iter().rev().find(|n| n.0 == name);
            found?.1.as_ref()
        })
    }
}

/// The comparisons in which two conditions differ, without their units.
pub(crate) fn of_conditions(before: &Expr, after: &Expr) -> Vec<Difference> {
    let mut d = Differ {
        before: Side::default(),
        after: Side::default(),
        out: Vec::new(),
    };
    d.conditions("condition", Some(before), Some(after));
    d.out
}

/// What each change of the set says otherwise, in the order of the set.
pub fn differences(c: &Comparison<'_>, used: &[Model]) -> Result<Vec<Vec<Difference>>, PrintError> {
    let altered = merging::altered(&c.followed, c.new).map_err(|message| PrintError {
        element: c.new.name.clone(),
        message,
    })?;
    let mut of: BTreeMap<&str, Vec<&Altered>> = BTreeMap::new();
    for a in &altered {
        of.entry(a.element.as_str()).or_default().push(a);
    }
    let side = |model| Side {
        model: Some(model),
        names: Rc::new(Names::of(model, used)),
        scope: Scope::new(),
    };
    let mut d = Differ {
        before: side(&c.followed),
        after: side(c.new),
        out: Vec::new(),
    };
    let mut all = Vec::new();
    for i in &c.items {
        match i.kind {
            Kind::Added => d.whole(false, i.current()),
            Kind::Removed => d.whole(true, i.current()),
            _ => d.item(i, of.get(i.current().id.as_str()).map_or(&[], |a| a)),
        }
        all.push(std::mem::take(&mut d.out));
    }
    Ok(all)
}

/// A value alone, or as something other than a comparison says it.
fn stated(text: impl Into<String>, value: Option<String>) -> Stated {
    Stated {
        text: text.into(),
        subject: None,
        feature: None,
        relation: None,
        value,
        unit: None,
    }
}

/// `text` as the value it is.
fn said(text: impl Into<String>) -> Stated {
    let text = text.into();
    stated(text.clone(), Some(text))
}

/// An identifier as a model writes the name it is of.
fn called(id: &str) -> String {
    let last = last_segment(id);
    if last.starts_with(char::is_uppercase) {
        last.to_string()
    } else {
        words(last)
    }
}

/// A value in digits, or as it is; a computation in the words of the model.
fn value(e: &Expr) -> String {
    match e {
        Expr::IntLit { value } => value.to_string(),
        Expr::DecimalLit { value } => value.to_string(),
        Expr::StringLit { value } => value.clone(),
        Expr::BoolLit { value } => value.to_string(),
        Expr::EnumLit { literal } => last_segment(literal).to_string(),
        Expr::Convert {
            value: v,
            factor: 1,
            ..
        } if is_number(v) => value(v),
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } if is_number(operand) => format!("-{}", value(operand)),
        e => text_of(e),
    }
}

fn is_number(e: &Expr) -> bool {
    matches!(e, Expr::IntLit { .. } | Expr::DecimalLit { .. })
}

fn text_of(e: &Expr) -> String {
    tuml::value_text(e)
        .or_else(|_| tuml::condition_text(e))
        .unwrap_or_else(|e| e.message)
}

/// The element a value is read from as it is.
fn feature(e: &Expr) -> Option<String> {
    match e {
        Expr::Formula { body } => feature(body),
        Expr::AttrRef { attr: id }
        | Expr::Member { attr: id, .. }
        | Expr::DerivedRef { derived: id }
        | Expr::Linked { end: id }
        | Expr::LinkedFrom { end: id, .. } => Some(id.clone()),
        _ => None,
    }
}

/// A quantifier without its body, the body, and the name it binds with the
/// list it is taken from.
struct Quantified<'e> {
    head: Value,
    body: &'e Expr,
    var: &'e str,
    list: Option<&'e str>,
}

fn quantified(e: &Expr) -> Option<Quantified<'_>> {
    let (body, var, list) = match e {
        Expr::Exists { var, list, body }
        | Expr::ForAll { var, list, body }
        | Expr::ElementsOf {
            var, list, body, ..
        }
        | Expr::Consecutive {
            var, list, body, ..
        } => (body, var, Some(list.as_str())),
        Expr::LinkedEach { var, body, .. }
        | Expr::Parts { var, body, .. }
        | Expr::EachWord { var, body, .. } => (body, var, None),
        _ => return None,
    };
    let mut head = serde_json::to_value(e).ok()?;
    for kind in head.as_object_mut()?.values_mut() {
        kind.as_object_mut()?.remove("body");
    }
    Some(Quantified {
        head,
        body,
        var,
        list,
    })
}

/// The parts `op` joins, whatever the parentheses.
fn joined<'e>(op: &BinaryOp, e: &'e Expr, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::Binary { op: o, lhs, rhs } if o == op => {
            joined(op, lhs, out);
            joined(op, rhs, out);
        }
        Expr::Formula { body } => joined(op, body, out),
        e => out.push(e),
    }
}

/// Whether a change of one into the other is a change of that condition, and
/// not another in its place.
fn alike(a: &Expr, b: &Expr) -> bool {
    match (comparison(a, true), comparison(b, true)) {
        (Some(x), Some(y)) => {
            x.measured == y.measured || (x.relation == y.relation && x.bound == y.bound)
        }
        (None, None) => match (quantified(a), quantified(b)) {
            (Some(x), Some(y)) => x.head == y.head,
            _ => false,
        },
        _ => false,
    }
}

fn flipped(s: Strictness) -> Strictness {
    match s {
        Strictness::Stricter => Strictness::Looser,
        Strictness::Looser => Strictness::Stricter,
        same => same,
    }
}

/// `text` (`-4.50`) as a count that compares with others.
fn count(text: &str) -> Option<i64> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(d) => (-1, d),
        None => (1, text),
    };
    qed_model::decimals::count(digits, 9).map(|n| sign * n)
}

/// What a bound that becomes another does to what passes.
fn effect(before: &Stated, after: &Stated) -> Option<Strictness> {
    use Relation::{AtLeast, AtMost, Equal, Less, More};
    if before.subject != after.subject || before.unit != after.unit {
        return None;
    }
    let (rb, ra) = (before.relation.clone()?, after.relation.clone()?);
    let (vb, va) = (before.value.as_deref()?, after.value.as_deref()?);
    if vb == va && ra == opposite(rb.clone()) {
        return Some(Strictness::Opposite);
    }
    let tighter = |yes| {
        Some(if yes {
            Strictness::Stricter
        } else {
            Strictness::Looser
        })
    };
    if vb == va {
        return match (rb, ra) {
            (AtLeast, More) | (AtMost, Less) | (AtLeast | AtMost, Equal) => tighter(true),
            (More, AtLeast) | (Less, AtMost) | (Equal, AtLeast | AtMost) => tighter(false),
            _ => None,
        };
    }
    let (b, a) = (count(vb)?, count(va)?);
    match (rb, ra) {
        (AtLeast | More, AtLeast | More) => tighter(a > b),
        (AtMost | Less, AtMost | Less) => tighter(a < b),
        _ => None,
    }
}

/// The fewest and the most values of a list, as what they ask of its number.
fn numbers(m: &Multiplicity, name: &str, feature: &str) -> [Option<Stated>; 2] {
    let of = |relation, phrase: &str, n: i64| Stated {
        text: format!("{phrase} {n}"),
        subject: Some(format!("the number of the {name}")),
        feature: Some(feature.to_string()),
        relation: Some(relation),
        value: Some(n.to_string()),
        unit: None,
    };
    [
        (m.lower > 0).then(|| of(Relation::AtLeast, "at least", m.lower)),
        m.upper.map(|n| of(Relation::AtMost, "at most", n)),
    ]
}

/// How many values there may be, in words.
fn quantity(m: &Multiplicity) -> Stated {
    said(match (m.lower, m.upper) {
        (0, Some(1)) => "optional".to_string(),
        (1, Some(1)) => "required".into(),
        (0, None) => "any number".into(),
        (n, None) => format!("at least {n}"),
        (0, Some(m)) => format!("at most {m}"),
        (n, Some(m)) => format!("from {n} to {m}"),
    })
}

fn quantities(b: &Multiplicity, a: &Multiplicity) -> Option<Strictness> {
    let most = |m: &Multiplicity| m.upper.unwrap_or(i64::MAX);
    let (up, down) = (
        a.lower > b.lower || most(a) < most(b),
        a.lower < b.lower || most(a) > most(b),
    );
    match (up, down) {
        (true, false) => Some(Strictness::Stricter),
        (false, true) => Some(Strictness::Looser),
        _ => None,
    }
}

fn protection(s: &Sensitivity) -> Stated {
    said(match s {
        Sensitivity::Personal => "personal data",
        Sensitivity::Secret => "secret",
    })
}

/// The type of an attribute without what is told apart from it: how many
/// values, their range, unit and length.
fn type_words(a: &Attribute) -> Option<Stated> {
    let mut bare = a.clone();
    bare.multiplicity = Multiplicity {
        lower: 1,
        upper: Some(1),
    };
    (bare.range, bare.unit, bare.decimals) = (None, None, None);
    (bare.length, bare.minimum_length, bare.sensitivity) = (None, None, None);
    (bare.initial, bare.creator) = (None, false);
    if let Some(k) = &mut bare.named_kind {
        (k.own_length, k.own_minimum, k.own_mark) = (false, false, false);
    }
    Some(match tuml::attribute_type(&bare) {
        Ok(t) => said(t),
        Err(_) => said(match &a.r#type {
            TypeRef::EnumTypeRef { target } | TypeRef::ClassTypeRef { target } => called(target),
            TypeRef::PrimTypeRef { prim } => format!("{prim:?}").to_lowercase(),
        }),
    })
}

/// The lower and the upper bound of a range, as what they ask of `subject`.
fn bounds(a: &Attribute) -> [Option<Stated>; 2] {
    let Some(r) = &a.range else {
        return [None, None];
    };
    bounds_of(r, &words(&a.name), Some(&a.id), a.decimals, a.unit.as_ref())
}

fn bounds_of(
    r: &Range,
    name: &str,
    feature: Option<&str>,
    resolution: Option<i64>,
    unit: Option<&Unit>,
) -> [Option<Stated>; 2] {
    let of = |relation, count: i64| {
        let value = r.number(count, resolution);
        let phrase = match relation {
            Relation::More => "greater than",
            Relation::AtLeast => "at least",
            Relation::Less => "less than",
            _ => "at most",
        };
        Stated {
            text: format!("{phrase} {}", value.replacen('-', "negative ", 1)),
            subject: Some(format!("the {name}")),
            feature: feature.map(str::to_string),
            relation: Some(relation),
            value: Some(value),
            unit: unit.map(|u| u.name.clone()),
        }
    };
    let low = match r.min_excluded {
        true => Relation::More,
        false => Relation::AtLeast,
    };
    let high = match r.max_excluded {
        true => Relation::Less,
        false => Relation::AtMost,
    };
    [
        r.has_min().then(|| of(low, r.min)),
        r.has_max().then(|| of(high, r.max)),
    ]
}

/// A length of a text, which must be so many characters.
fn length(relation: Relation, n: Option<i64>) -> Option<Stated> {
    let n = n?;
    let phrase = match relation {
        Relation::AtLeast => "at least",
        _ => "at most",
    };
    Some(Stated {
        text: format!("{phrase} {n} characters"),
        subject: Some("the length".into()),
        relation: Some(relation),
        unit: Some("characters".into()),
        ..stated("", Some(n.to_string()))
    })
}

/// A property read as what the metamodel says it holds.
macro_rules! read {
    ($of:ty, $v:expr) => {
        serde_json::from_value::<$of>($v.clone()).ok()
    };
}

struct Differ<'m> {
    before: Side<'m>,
    after: Side<'m>,
    out: Vec<Difference>,
}

impl Differ<'_> {
    fn put(
        &mut self,
        property: &str,
        before: Option<Stated>,
        after: Option<Stated>,
        effect: Option<Strictness>,
    ) {
        if before != after {
            self.out.push(Difference {
                property: property.to_string(),
                name: merging::property(property),
                old: before,
                new: after,
                effect,
            });
        }
    }

    /// A bound that may be there or not: one more is stricter.
    fn bound(&mut self, property: &str, before: Option<Stated>, after: Option<Stated>) {
        let effect = match (&before, &after) {
            (Some(b), Some(a)) => effect(b, a),
            (None, Some(_)) => Some(Strictness::Stricter),
            _ => Some(Strictness::Looser),
        };
        self.put(property, before, after, effect);
    }

    /// What an element added or removed says.
    fn whole(&mut self, removed: bool, e: &Element) {
        let model = if removed {
            self.before.model
        } else {
            self.after.model
        };
        let Some(model) = model else { return };
        let one = |d: &mut Self, property: &str, said: Option<Stated>| {
            let (b, a) = if removed { (said, None) } else { (None, said) };
            d.put(property, b, a, None);
        };
        let classes = || model.classes.iter();
        match e.kind {
            ElementKind::Attribute => {
                let of = |a: &&Attribute| a.id == e.id;
                let Some(a) = classes().flat_map(|c| &c.attrs).find(of) else {
                    return;
                };
                one(self, "type", type_words(a));
                let m = &a.multiplicity;
                match numbers(m, &words(&a.name), &a.id) {
                    of if m.upper != Some(1) && of.iter().any(Option::is_some) => {
                        of.into_iter().for_each(|n| one(self, "multiplicity", n));
                    }
                    _ => one(self, "multiplicity", Some(quantity(m))),
                }
                for b in bounds(a) {
                    one(self, "range", b);
                }
                if a.range.is_none() {
                    one(self, "unit", a.unit.as_ref().map(|u| said(&u.name)));
                }
                let least = length(Relation::AtLeast, a.minimum_length);
                one(self, "minimumLength", least);
                let most = a.length.filter(|_| !a.default_length);
                one(self, "length", length(Relation::AtMost, most));
                let initial = a.initial.as_ref().map(|x| self.initial(removed, a, x));
                one(self, "initial", initial);
                let mark = a.sensitivity.as_ref().map(protection);
                one(self, "sensitivity", mark);
            }
            ElementKind::Rule => {
                let of = |i: &&qed_model::ir::Invariant| i.id == e.id;
                if let Some(i) = classes().flat_map(|c| &c.invariants).find(of) {
                    self.one_sided(removed, "expr", &i.expr, &i.params);
                }
            }
            ElementKind::Preference => {
                if let Some(p) = model.preferences.iter().find(|p| p.id == e.id) {
                    self.one_sided(removed, "condition", &p.condition, &[]);
                    if let Some(x) = &p.applies {
                        self.one_sided(removed, "applies", x, &[]);
                    }
                    one(self, "weight", Some(said(p.weight.to_string())));
                }
            }
            ElementKind::Transition => {
                let machines = classes().filter_map(|c| c.statemachine.as_ref());
                let t = machines.flat_map(|m| &m.transitions).find(|t| t.id == e.id);
                if let Some(t) = t
                    && let Some(g) = &t.guard
                {
                    self.one_sided(removed, "guard", g, &t.event.params);
                }
            }
            ElementKind::Derived => {
                let of = |d: &&Derived| d.id == e.id;
                if let Some(d) = classes().flat_map(|c| &c.derived).find(of) {
                    let side = if removed { &self.before } else { &self.after };
                    let v = computed(side, &d.value);
                    one(self, "value", Some(v));
                }
            }
            ElementKind::Slot => {
                let v = self.slot(removed, e);
                one(self, "value", v);
            }
            _ => {}
        }
    }

    fn one_sided(&mut self, removed: bool, property: &str, e: &Expr, params: &[Parameter]) {
        self.scope(params, params);
        let mut parts = Vec::new();
        joined(&BinaryOp::And, e, &mut parts);
        for p in parts {
            let side = if removed { &self.before } else { &self.after };
            let s = statement(side, p, true);
            let (b, a) = if removed {
                (Some(s), None)
            } else {
                (None, Some(s))
            };
            self.put(property, b, a, None);
        }
    }

    fn scope(&mut self, before: &[Parameter], after: &[Parameter]) {
        let of = |all: &[Parameter]| {
            let one = |p: &Parameter| (p.name.clone(), p.unit.clone());
            all.iter().map(one).collect()
        };
        self.before.scope = of(before);
        self.after.scope = of(after);
    }

    /// The value a new object starts with, in the unit of its attribute.
    fn initial(&self, removed: bool, a: &Attribute, x: &Expr) -> Stated {
        let side = if removed { &self.before } else { &self.after };
        let mut s = computed(side, x);
        if s.unit.is_none() {
            s.unit = a.unit.as_ref().map(|u| u.name.clone());
        }
        s
    }

    /// The value written for an instance.
    fn slot(&self, removed: bool, e: &Element) -> Option<Stated> {
        let side = if removed { &self.before } else { &self.after };
        let instance = side.model?.instances.iter().find(|i| i.name == e.owner)?;
        let last = last_segment(&e.id);
        let of = |s: &&qed_model::ir::Slot| last_segment(&s.feature) == last;
        let slot = instance.slots.iter().find(of)?;
        let text = e.text.split_once(": ").map_or(e.text.as_str(), |t| t.1);
        fn value(d: &Datum) -> Option<String> {
            Some(match d {
                Datum::IntDatum { value } => value.to_string(),
                Datum::DecimalDatum { value } => value.to_string(),
                Datum::TextDatum { value } => value.clone(),
                Datum::BoolDatum { value } => value.to_string(),
                Datum::LiteralDatum { literal } => last_segment(literal).to_string(),
                Datum::ObjectDatum { instance } => instance.clone(),
                Datum::ListDatum { .. } => return None,
            })
        }
        let unit = side.names.attribute(&slot.feature);
        let unit = unit.and_then(|a| a.unit.as_ref());
        Some(Stated {
            subject: Some(format!("the {}", words(last))),
            feature: Some(slot.feature.clone()),
            unit: unit.map(|u| u.name.clone()),
            ..stated(text, value(&slot.value).or_else(|| Some(text.into())))
        })
    }

    /// What an element of both states says otherwise.
    fn item(&mut self, i: &Item, altered: &[&Altered]) {
        let (Some(b), Some(a)) = (&i.base, &i.after) else {
            return;
        };
        let mut left: Vec<&Altered> = Vec::new();
        // An attribute's type, range and unit are told together.
        if altered.iter().any(|x| x.class == "Attribute") {
            self.attribute(&a.id);
        }
        for x in altered {
            if !self.known(x, b, a) {
                left.push(x);
            }
        }
        if altered.is_empty() && b.text != a.text {
            // What the element says of another: a state, that it is initial.
            let property = match a.kind {
                ElementKind::State => "initial",
                _ => "text",
            };
            let (x, y) = differing(&b.text, &a.text);
            self.put(property, some(x), some(y), None);
        }
        // The words that differ, when they can only be of one property.
        for x in &left {
            let (was, is) = match left.as_slice() {
                [_] if self.out.is_empty() => differing(&b.text, &a.text),
                _ => (b.text.clone(), a.text.clone()),
            };
            if b.text == a.text {
                continue;
            }
            self.put(&x.property, some(was), some(is), None);
        }
        if b.description != a.description && !altered.iter().any(|x| x.property == "description") {
            let of = |d: &Option<String>| d.as_ref().map(|d| stated(d, None));
            self.put("description", of(&b.description), of(&a.description), None);
        }
    }

    fn attribute(&mut self, id: &str) {
        let (Some(b), Some(a)) = (
            self.before.names.attributes.get(id).copied(),
            self.after.names.attributes.get(id).copied(),
        ) else {
            return;
        };
        self.put("type", type_words(b), type_words(a), None);
        self.quantities(&b.multiplicity, &a.multiplicity, id);
        let unit = |a: &Attribute| a.unit.as_ref().map(|u| said(&u.name));
        self.put("unit", unit(b), unit(a), None);
        let digits = |a: &Attribute| a.decimals.map(|n| said(n.to_string()));
        self.put("decimals", digits(b), digits(a), None);
        for (x, y) in bounds(b).into_iter().zip(bounds(a)) {
            self.bound("range", x, y);
        }
        let least = |a: &Attribute| length(Relation::AtLeast, a.minimum_length);
        self.bound("minimumLength", least(b), least(a));
        let most = |a: &Attribute| {
            let stated = a.length.filter(|_| !a.default_length);
            length(Relation::AtMost, stated)
        };
        self.bound("length", most(b), most(a));
        let x = b.initial.as_ref().map(|x| self.initial(true, b, x));
        let y = a.initial.as_ref().map(|x| self.initial(false, a, x));
        self.put("initial", x, y, None);
        let mark = |a: &Attribute| a.sensitivity.as_ref().map(protection);
        self.put("sensitivity", mark(b), mark(a), None);
    }

    fn quantities(&mut self, b: &Multiplicity, a: &Multiplicity, id: &str) {
        // Of two lists, the bounds of their number.
        if b.upper != Some(1) && a.upper != Some(1) {
            let of = |m| numbers(m, &words(last_segment(id)), id);
            for (x, y) in of(b).into_iter().zip(of(a)) {
                self.bound("multiplicity", x, y);
            }
        } else if b != a {
            let effect = quantities(b, a);
            self.put("multiplicity", Some(quantity(b)), Some(quantity(a)), effect);
        }
    }

    /// Whether the property has words of its own, said here.
    fn known(&mut self, x: &Altered, b: &Element, a: &Element) -> bool {
        let number = |v: &Value| v.as_i64().map(|n| said(n.to_string()));
        match (x.class.as_str(), x.property.as_str()) {
            (
                "Attribute",
                "type" | "kind" | "namedKind" | "format" | "multiplicity" | "range" | "unit"
                | "decimals" | "length" | "minimumLength" | "defaultLength" | "initial"
                | "sensitivity",
            ) => {}
            (_, "multiplicity") => {
                let (b, a) = (read!(Multiplicity, x.before), read!(Multiplicity, x.after));
                if let (Some(b), Some(a)) = (b, a) {
                    self.quantities(&b, &a, &x.element);
                }
            }
            (class, "expr" | "guard" | "condition" | "applies" | "afterwards") => {
                let find = |m: Option<&Model>| parameters(m, class, &a.id);
                let (b, a) = (find(self.before.model), find(self.after.model));
                self.scope(&b, &a);
                let (b, a) = (read!(Expr, x.before), read!(Expr, x.after));
                self.conditions(&x.property, b.as_ref(), a.as_ref());
            }
            ("Derived", "value") => {
                self.scope(&[], &[]);
                let (b, a) = (read!(Expr, x.before), read!(Expr, x.after));
                let b = b.map(|e| computed(&self.before, &e));
                let a = a.map(|e| computed(&self.after, &e));
                self.put("value", b, a, None);
            }
            ("Slot", "value") => {
                let (b, a) = (self.slot(true, b), self.slot(false, a));
                self.put("value", b, a, None);
            }
            ("Transition", "effect") => {
                let b = read!(Vec<Assignment>, x.before).unwrap_or_default();
                let a = read!(Vec<Assignment>, x.after).unwrap_or_default();
                let params = |m: Option<&Model>| parameters(m, "Transition", &x.element);
                let (pb, pa) = (params(self.before.model), params(self.after.model));
                self.scope(&pb, &pa);
                self.assignments(&b, &a);
            }
            ("Transition", "after") => {
                let of = |v: &Value| {
                    let ms = v.as_i64()?;
                    let unit = Some("milliseconds".to_string());
                    Some(Stated {
                        unit,
                        ..stated(duration_words(ms), Some(ms.to_string()))
                    })
                };
                self.put("after", of(&x.before), of(&x.after), None);
            }
            (_, "textMaximum" | "length") => {
                let of = |v: &Value| length(Relation::AtMost, v.as_i64());
                self.bound(&x.property, of(&x.before), of(&x.after));
            }
            (_, "minimumLength") => {
                let of = |v: &Value| length(Relation::AtLeast, v.as_i64());
                self.bound(&x.property, of(&x.before), of(&x.after));
            }
            (_, "version" | "weight" | "page") => {
                self.put(&x.property, number(&x.before), number(&x.after), None);
            }
            (_, "description") => {
                let of = |v: &Value| v.as_str().map(|d| stated(d, None));
                self.put(&x.property, of(&x.before), of(&x.after), None);
            }
            (_, "sensitivity") => {
                let of = |v: &Value| read!(Sensitivity, v).map(|s| protection(&s));
                self.put(&x.property, of(&x.before), of(&x.after), None);
            }
            _ => return self.plain(x),
        }
        true
    }

    /// A text, a name, a truth value or a list of names.
    fn plain(&mut self, x: &Altered) -> bool {
        let one = |v: &Value| -> Option<Option<Stated>> {
            Some(match v {
                Value::Null => None,
                Value::Bool(b) => Some(said(b.to_string())),
                Value::String(s) if x.names => {
                    Some(stated(called(s), Some(last_segment(s).to_string())))
                }
                Value::String(s) => Some(said(s)),
                _ => return None,
            })
        };
        let all = |v: &Value| -> Option<Vec<Stated>> {
            v.as_array()?.iter().map(|v| one(v).flatten()).collect()
        };
        if let (Some(b), Some(a)) = (all(&x.before), all(&x.after)) {
            for s in b.iter().filter(|s| !a.contains(s)) {
                self.put(&x.property, Some(s.clone()), None, None);
            }
            for s in a.iter().filter(|s| !b.contains(s)) {
                self.put(&x.property, None, Some(s.clone()), None);
            }
            return true;
        }
        match (one(&x.before), one(&x.after)) {
            (Some(b), Some(a)) => {
                self.put(&x.property, b, a, None);
                true
            }
            _ => false,
        }
    }

    /// The values an event sets, by the attribute each is given to.
    fn assignments(&mut self, b: &[Assignment], a: &[Assignment]) {
        let set = |side: &Side, x: &Assignment| {
            let mut s = computed(side, &x.value);
            if s.unit.is_none() {
                let unit = side.names.attribute(&x.target);
                s.unit = unit.and_then(|a| a.unit.as_ref()).map(|u| u.name.clone());
            }
            s.subject = Some(format!("the {}", words(last_segment(&x.target))));
            s.feature = Some(x.target.clone());
            s
        };
        for x in b {
            let to = a.iter().find(|y| y.target == x.target);
            let to = to.map(|y| set(&self.after, y));
            self.put("effect", Some(set(&self.before, x)), to, None);
        }
        for y in a.iter().filter(|y| !b.iter().any(|x| x.target == y.target)) {
            self.put("effect", None, Some(set(&self.after, y)), None);
        }
    }

    /// The comparisons in which two conditions differ. One more condition
    /// lets fewer values through.
    fn conditions(&mut self, property: &str, before: Option<&Expr>, after: Option<&Expr>) {
        match (before, after) {
            (Some(b), Some(a)) => self.condition(property, b, a, true),
            (None, Some(a)) => {
                let s = statement(&self.after, a, true);
                self.put(property, None, Some(s), Some(Strictness::Stricter));
            }
            (Some(b), None) => {
                let s = statement(&self.before, b, true);
                self.put(property, Some(s), None, Some(Strictness::Looser));
            }
            (None, None) => {}
        }
    }

    /// The same of two conditions, or when not `wanted`, of their opposites.
    fn condition(&mut self, property: &str, b: &Expr, a: &Expr, wanted: bool) {
        if b == a {
            return;
        }
        match (b, a) {
            (Expr::Formula { body }, _) => return self.condition(property, body, a, wanted),
            (_, Expr::Formula { body }) => return self.condition(property, b, body, wanted),
            (
                Expr::Unary {
                    op: UnaryOp::Not,
                    operand: x,
                },
                Expr::Unary {
                    op: UnaryOp::Not,
                    operand: y,
                },
            ) => return self.condition(property, x, y, !wanted),
            _ => {}
        }
        let is = |e: &Expr, o: BinaryOp| matches!(e, Expr::Binary { op, .. } if *op == o);
        for op in [BinaryOp::And, BinaryOp::Or] {
            if (is(b, op.clone()) || is(a, op.clone())) && self.parts(property, &op, b, a, wanted) {
                return;
            }
        }
        if let (Some(x), Some(y)) = (quantified(b), quantified(a))
            && x.head == y.head
        {
            for side in [&mut self.before, &mut self.after] {
                let of = |id: &str| side.names.attribute(id)?.unit.clone();
                let unit = x.list.and_then(of);
                side.scope.push((x.var.to_string(), unit));
            }
            self.condition(property, x.body, y.body, wanted);
            self.before.scope.pop();
            self.after.scope.pop();
            return;
        }
        // What is asked of each and what is asked of one do not compare.
        let whole = quantified(b).is_none() && quantified(a).is_none();
        let (b, a) = (
            statement(&self.before, b, wanted),
            statement(&self.after, a, wanted),
        );
        let effect = effect(&b, &a).filter(|_| whole);
        self.put(property, Some(b), Some(a), effect);
    }

    /// Conditions joined by `op`, those that differ told one by one; false
    /// when they have nothing in common.
    fn parts(&mut self, property: &str, op: &BinaryOp, b: &Expr, a: &Expr, wanted: bool) -> bool {
        let (mut was, mut is) = (Vec::new(), Vec::new());
        joined(op, b, &mut was);
        joined(op, a, &mut is);
        let all = was.len().max(is.len());
        // The same parts in another order hold alike: nothing to tell but
        // that the sentence is another.
        was.retain(|x| match is.iter().position(|y| y == x) {
            Some(k) => {
                is.remove(k);
                false
            }
            None => true,
        });
        if was.is_empty() && is.is_empty() {
            return false;
        }
        let mut pairs = Vec::new();
        was.retain(|x| match is.iter().position(|y| alike(x, y)) {
            Some(k) => {
                pairs.push((*x, is.remove(k)));
                false
            }
            None => true,
        });
        // Nothing in common: one condition in the place of another.
        if was.len().max(is.len()) == all {
            return false;
        }
        for (x, y) in pairs {
            self.condition(property, x, y, wanted);
        }
        if let ([x], [y]) = (was.as_slice(), is.as_slice()) {
            self.condition(property, x, y, wanted);
            return true;
        }
        // One more part of `and` is stricter, one more of `or` looser.
        let more = match (op, wanted) {
            (BinaryOp::And, true) | (BinaryOp::Or, false) => Strictness::Stricter,
            _ => Strictness::Looser,
        };
        for x in was {
            let s = statement(&self.before, x, wanted);
            self.put(property, Some(s), None, Some(flipped(more.clone())));
        }
        for y in is {
            let s = statement(&self.after, y, wanted);
            self.put(property, None, Some(s), Some(more.clone()));
        }
        true
    }
}

fn some(text: String) -> Option<Stated> {
    (!text.is_empty()).then(|| said(text))
}

/// The parameters a condition of an element may read.
fn parameters(m: Option<&Model>, class: &str, id: &str) -> Vec<Parameter> {
    let Some(m) = m else { return Vec::new() };
    let found = match class {
        "Invariant" => {
            let mut all = m.classes.iter().flat_map(|c| &c.invariants);
            all.find(|i| i.id == id).map(|i| &i.params)
        }
        "Transition" => {
            let machines = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
            let mut all = machines.flat_map(|m| &m.transitions);
            all.find(|t| t.id == id).map(|t| &t.event.params)
        }
        "Query" => m.queries.iter().find(|q| q.id == id).map(|q| &q.params),
        _ => None,
    };
    found.cloned().unwrap_or_default()
}

/// A value with its unit.
fn computed(side: &Side, e: &Expr) -> Stated {
    Stated {
        unit: side.unit(e),
        ..stated(text_of(e), Some(value(e)))
    }
}

/// What a condition asks, or when not `wanted`, what its opposite does.
fn statement(side: &Side, e: &Expr, wanted: bool) -> Stated {
    let text = match wanted {
        true => tuml::condition_text(e),
        false => tuml::condition_text(&Expr::Unary {
            op: UnaryOp::Not,
            operand: Box::new(e.clone()),
        }),
    };
    let mut s = stated(text.unwrap_or_else(|_| text_of(e)), None);
    let mut of = |x: &Expr| {
        s.subject = Some(text_of(x));
        s.feature = feature(x);
    };
    if let Some(c) = comparison(e, wanted) {
        of(c.measured);
        s.relation = Some(c.relation);
        s.value = Some(value(c.bound));
        s.unit = match c.bound {
            // The bound says its own unit (`at least 3 metres`).
            Expr::Convert { unit, .. } => Some(unit.name.clone()),
            bound => units::shorter(side.unit(c.measured), side.unit(bound)),
        };
        return s;
    }
    // What a quantifier asks of each, when it asks one thing.
    if wanted && let Some(q) = quantified(e) {
        let mut scope = side.scope.clone();
        let of = |id: &str| side.names.attribute(id)?.unit.clone();
        scope.push((q.var.to_string(), q.list.and_then(of)));
        let inside = Side {
            model: side.model,
            names: Rc::clone(&side.names),
            scope,
        };
        let inner = statement(&inside, q.body, true);
        return Stated {
            text: s.text,
            ..inner
        };
    }
    match e {
        Expr::Presence { value: x, .. }
        | Expr::TextTest { text: x, .. }
        | Expr::Contains { text: x, .. }
        | Expr::KindTest { value: x, .. } => of(x),
        _ => {}
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The effect of the one difference between two conditions of a flight.
    fn effect_of(old: &str, new: &str) -> Vec<Option<Strictness>> {
        let of = |rule: &str| {
            let text = format!(
                "Model M, version 1.\n\nA Flight has:\n  - rise: decimal\n  - open: boolean\n  - marks: list of at most 9 integer from 0 to 9\n\nRule \"r\" for a Flight:\n  {rule}.\n"
            );
            let m = tuml::parse(&text).unwrap_or_else(|e| panic!("{rule}: {e}"));
            m.classes[0].invariants[0].expr.clone()
        };
        let all = of_conditions(&of(old), &of(new));
        all.into_iter().map(|d| d.effect).collect()
    }

    #[test]
    fn the_effect_of_a_change_on_what_passes() {
        use Strictness::{Looser, Opposite, Stricter};
        for (old, new, effect) in [
            (
                "the rise is at most 3",
                "the rise is at most 2.5",
                Some(Stricter),
            ),
            (
                "the rise is at most 3",
                "the rise is less than 3",
                Some(Stricter),
            ),
            (
                "the rise is at most 3",
                "the rise is greater than 3",
                Some(Opposite),
            ),
            (
                "the rise is at least 3",
                "the rise is at least negative 1",
                Some(Looser),
            ),
            (
                "the rise is equal to 3",
                "the rise is at least 3",
                Some(Looser),
            ),
            ("the rise is equal to 3", "the rise is equal to 4", None),
            ("the rise is at least 3", "the rise is at most 4", None),
            // Under `not`, a looser bound is stricter.
            (
                "not (the rise is at most 3 and the open is equal to true)",
                "not (the rise is at most 4 and the open is equal to true)",
                Some(Stricter),
            ),
            // One more part.
            (
                "the rise is at most 3",
                "the rise is at most 3 and the open is equal to true",
                Some(Stricter),
            ),
            (
                "the rise is at most 3",
                "the rise is at most 3 or the open is equal to true",
                Some(Looser),
            ),
            (
                "not (the rise is at most 3)",
                "not (the rise is at most 3 and the open is equal to true)",
                Some(Looser),
            ),
            // Of each element, and of one instead.
            (
                "for each mark of the marks, the mark is at most 5",
                "for each mark of the marks, the mark is at most 4",
                Some(Stricter),
            ),
            (
                "for each mark of the marks, the mark is at most 5",
                "there is a mark of the marks such that the mark is at most 4",
                None,
            ),
        ] {
            assert_eq!(effect_of(old, new), [effect], "{old} -> {new}");
        }
        // Parts in another order hold alike.
        let (a, b) = ("the rise is at most 3", "the open is equal to true");
        assert_eq!(
            effect_of(&format!("{a} and {b}"), &format!("{b} and {a}")),
            [None]
        );
    }
}
