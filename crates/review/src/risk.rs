//! Hazards of a change: what a reviewer must check, named, with a category,
//! from typed rules (one per kind of change and kind of element, as Briand
//! 2006 and Lehnert 2013 type change impact), not from a score. A risk
//! matrix or a single number mis-ranks (Cox 2008) and colour alone biases;
//! so each hazard is a sentence with a category word, counted per category.

use qed_model::ir::{
    Attribute, Class, Expr, Model, Range, Sensitivity, State, Transition, TypeRef,
};
use qed_model::library::{Consequence, Strictness};
use qed_model::telling::{Aspect, HazardTold};
use qed_model::tuml::names::replace_word;
use qed_model::tuml::{Element, ElementKind, names};

use crate::changes::{Comparison, Item, Kind, name};
use crate::differences::of_conditions;
use crate::{data, nesting, telling};

/// What a hazard puts at stake, most serious first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Category {
    /// A rule or a guard that protected the model is removed or changed.
    Safety,
    /// Stored values must be converted, or are lost.
    Data,
    /// Clients see a different API, event or contract.
    Interface,
    /// What happens on an event changes.
    Behaviour,
    /// Memory or code on fixed-size targets grows.
    Resources,
}

impl Category {
    pub fn words(self) -> &'static str {
        match self {
            Category::Safety => "safety",
            Category::Data => "data",
            Category::Interface => "interface",
            Category::Behaviour => "behaviour",
            Category::Resources => "resources",
        }
    }

    /// A well-known sign, always shown with the word.
    pub fn icon(self) -> &'static str {
        match self {
            Category::Safety => "🛡",
            Category::Data => "🗄",
            Category::Interface => "🔌",
            Category::Behaviour => "⚙",
            Category::Resources => "📦",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hazard {
    pub category: Category,
    /// What it is, in facts: its sentence is made of these.
    pub told: HazardTold,
    /// The change it is of, by its place in the change set.
    pub item: usize,
    /// The element, as its IR identifier.
    pub element: String,
    pub sentence: String,
    /// A range before and after, for a number line.
    pub ranges: Option<(Range, Range)>,
}

fn class<'m>(m: &'m Model, name: &str) -> Option<&'m Class> {
    m.classes.iter().find(|c| c.name == name)
}

fn attr<'m>(m: &'m Model, id: &str) -> Option<&'m Attribute> {
    m.classes.iter().flat_map(|c| &c.attrs).find(|a| a.id == id)
}

fn transition<'m>(m: &'m Model, id: &str) -> Option<&'m Transition> {
    m.classes
        .iter()
        .filter_map(|c| c.statemachine.as_ref())
        .flat_map(|sm| &sm.transitions)
        .find(|t| t.id == id)
}

/// A value that is less protected than before, or newly a secret.
fn marks(before: &Attribute, after: &Attribute) -> Option<(Category, Consequence, Aspect)> {
    use Sensitivity::{Personal, Secret};
    let exposed = |aspect| Some((Category::Safety, Consequence::Exposed, aspect));
    match (&before.sensitivity, &after.sensitivity) {
        (Some(Secret), None | Some(Personal)) => exposed(Aspect::Secrecy),
        (Some(Personal), None) => exposed(Aspect::Privacy),
        (None | Some(Personal), Some(Secret)) => {
            Some((Category::Data, Consequence::Converted, Aspect::Secrecy))
        }
        _ => None,
    }
}

/// Bytes of the smallest fixed-width integer that holds a range.
fn width(r: &Range) -> u8 {
    // A range with one bound (a decimal's) has no fixed width.
    if r.unbounded.is_some() {
        return 8;
    }
    let fits = |lo: i64, hi: i64| r.min >= lo && r.max <= hi;
    if fits(i64::from(i8::MIN), i64::from(u8::MAX)) && (r.min >= 0 || r.max <= i64::from(i8::MAX)) {
        1
    } else if fits(i64::from(i16::MIN), i64::from(u16::MAX))
        && (r.min >= 0 || r.max <= i64::from(i16::MAX))
    {
        2
    } else if fits(i64::from(i32::MIN), i64::from(u32::MAX)) {
        4
    } else {
        8
    }
}

fn stored(m: &Model, owner: &str) -> bool {
    // Every class is stored by the service targets and held by the
    // fixed-size ones; an association is stored too.
    class(m, owner).is_some() || m.associations.iter().any(|a| a.name == owner)
}

/// The state with this identifier.
fn state<'m>(m: &'m Model, id: &str) -> Option<&'m State> {
    let machines = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
    machines.flat_map(|sm| &sm.states).find(|s| s.id == id)
}

/// What a removed transition changes: the event goes elsewhere (a new
/// transition from the same state on the same event, or one of a state around
/// it, which happens inside too), or is no longer accepted in that state.
/// With the new state, when there is one; none when a state around it does
/// the same.
fn removed_transition(
    old: &Model,
    new: &Model,
    t: &Transition,
) -> Option<(Aspect, Option<String>)> {
    let same = |m: &Model, source: &str| -> Vec<Transition> {
        m.classes
            .iter()
            .filter_map(|c| c.statemachine.as_ref())
            .flat_map(|m| m.transitions.iter())
            .filter(|u| u.source == source && u.event.name == t.event.name)
            .cloned()
            .collect()
    };
    let before = same(old, &t.source);
    let after = same(new, &t.source);
    let added: Vec<&Transition> = after
        .iter()
        .filter(|u| !before.iter().any(|b| b.id == u.id))
        .collect();
    let becomes = |u: &Transition| Some(names::last_segment(&u.target).to_string());
    if let [u] = added.as_slice() {
        return Some((Aspect::BecomesOther, becomes(u)));
    }
    if !after.is_empty() {
        return Some((Aspect::BecomesNone, None));
    }
    let around = nesting::around(new, &t.source);
    let outer = (around.iter().map(|s| same(new, s))).find(|all| !all.is_empty());
    match outer.as_deref() {
        None => Some((Aspect::EventRefused, None)),
        Some([u]) if u.target != t.target => Some((Aspect::BecomesOther, becomes(u))),
        Some([u])
            if (&u.guard, &u.effect, &u.updates, &u.calls)
                == (&t.guard, &t.effect, &t.updates, &t.calls) =>
        {
            None
        }
        Some([_]) => Some((Aspect::Doing, None)),
        Some(_) => Some((Aspect::BecomesNone, None)),
    }
}

/// How a condition changed when one comparison in it did: reversed, or so
/// that more (weaker) or fewer (stronger) values pass, with what it was and
/// is. None when more changed, or another value is compared.
fn guard_change(before: &Expr, after: &Expr) -> Option<(Consequence, String, String)> {
    let all = of_conditions(before, after);
    let [d] = all.as_slice() else {
        return None;
    };
    let (b, a) = (d.old.as_ref()?, d.new.as_ref()?);
    if b.subject.is_none() || b.subject != a.subject || b.relation.is_none() {
        return None;
    }
    let consequence = match d.effect {
        Some(Strictness::Opposite) => Consequence::ConditionReversed,
        Some(Strictness::Looser) => Consequence::ConditionWeaker,
        Some(Strictness::Stricter) => Consequence::ConditionStricter,
        None => Consequence::ConditionChanged,
    };
    Some((consequence, b.text.clone(), a.text.clone()))
}

/// A condition that changed, with how when one comparison of it did.
fn compared(before: &Expr, after: &Expr, told: impl Fn(Consequence) -> HazardTold) -> HazardTold {
    match guard_change(before, after) {
        Some((consequence, was, is)) => HazardTold {
            aspect: Some(Aspect::Comparison),
            old: Some(was),
            new: Some(is),
            ..told(consequence)
        },
        None => told(Consequence::ConditionChanged),
    }
}

/// The hazard of an item, before what is particular to it: its element as the
/// sentences call it.
fn told_of(i: &Item, consequence: Consequence) -> HazardTold {
    let e = i.current();
    let before = i.before.as_ref();
    let renamed = i.kind == Kind::Renamed;
    let (mut owner, last) = (e.owner.as_str(), |e: &Element| {
        names::last_segment(&e.id).to_string()
    });
    let was = before.filter(|_| renamed || i.kind == Kind::Moved);
    let name = match (e.kind, was) {
        (ElementKind::Class, Some(b)) => b.id.clone(),
        (ElementKind::Class, None) => e.id.clone(),
        (ElementKind::Attribute, Some(b)) => {
            owner = b.owner.as_str();
            name(b)
        }
        (ElementKind::Attribute | ElementKind::Query, None) => names::words(&last(e)),
        (ElementKind::State, Some(b)) => last(b),
        // A value that is gone is called as it was, whatever became of it.
        (ElementKind::Literal, _) => before.map(last).unwrap_or_default(),
        (ElementKind::State, None) => last(e),
        _ => name(e),
    };
    HazardTold {
        consequence,
        kind: data::kind(e.kind),
        alteration: data::alteration(i.kind),
        aspect: None,
        name,
        owner: owner.to_string(),
        old: None,
        new: None,
        event: None,
        source: None,
        target: None,
        parameter: None,
        given: None,
    }
}

/// The hazards of a change set, most serious category first, in the order
/// of the change set within a category.
pub fn hazards(c: &Comparison<'_>) -> Vec<Hazard> {
    // An ablation for studies and benchmarks: the review without hazards
    // (and so in change-set order), as `QED_HINTS=generic` is for hints.
    if off() { Vec::new() } else { every_hazard(c) }
}

/// [`hazards`] whatever the environment says: for a decision, which nobody
/// may change by setting a variable.
pub fn every_hazard(c: &Comparison<'_>) -> Vec<Hazard> {
    // An element of both states has one identifier in these two.
    use Consequence as C;
    let (old, new) = (&c.followed, c.new);
    let mut out: Vec<Hazard> = Vec::new();
    let mut ranges = Vec::new();
    for (at, i) in c.items.iter().enumerate() {
        let e = i.current();
        let owner = e.owner.as_str();
        let told = |consequence| told_of(i, consequence);
        let about = |consequence, aspect| HazardTold {
            aspect: Some(aspect),
            ..told(consequence)
        };
        let mut put = |category, told: HazardTold| {
            out.push(Hazard {
                category,
                item: at,
                element: i.element().id.clone(),
                sentence: telling::hazard(&told),
                told,
                ranges: None,
            });
        };
        match (e.kind, i.kind) {
            (ElementKind::Class, Kind::Removed) => put(Category::Data, told(C::Lost)),
            (ElementKind::Class, Kind::Renamed) => put(Category::Interface, told(C::Renamed)),
            (ElementKind::Right, Kind::Added | Kind::Changed) => {
                put(Category::Safety, told(C::MayDoMore));
            }
            (ElementKind::Right, Kind::Removed) => put(Category::Interface, told(C::Withdrawn)),
            (ElementKind::Actor, Kind::Changed) => put(Category::Safety, told(C::MayDoMore)),
            (ElementKind::Attribute, Kind::Removed) if stored(old, owner) => {
                put(Category::Data, told(C::Lost));
            }
            (ElementKind::Attribute, Kind::Added) => {
                // Of a class that is new too, nothing is stored yet.
                if let Some(a) = attr(new, &e.id)
                    && class(old, owner).is_some()
                    && a.initial.is_none()
                    && a.multiplicity.lower > 0
                    && !matches!(a.r#type, TypeRef::ClassTypeRef { .. })
                {
                    put(Category::Data, told(C::Missing));
                }
            }
            (ElementKind::Attribute, Kind::Renamed | Kind::Moved) => {
                put(Category::Interface, told(C::Renamed));
            }
            (ElementKind::Attribute, Kind::Changed) => {
                let (Some(b), Some(a)) = (attr(old, &e.id), attr(new, &e.id)) else {
                    continue;
                };
                if b.r#type != a.r#type || b.kind != a.kind {
                    put(Category::Data, about(C::Converted, Aspect::TypeOfValues));
                }
                if let Some((category, consequence, aspect)) = marks(b, a) {
                    put(category, about(consequence, aspect));
                }
                if b.multiplicity != a.multiplicity
                    || b.length != a.length
                    || a.minimum_length > b.minimum_length
                {
                    put(Category::Data, about(C::MayNotFit, Aspect::HowMany));
                }
                if a.format.is_some() && a.format != b.format {
                    put(Category::Data, about(C::MayNotFit, Aspect::TypeOfValues));
                }
                match (&b.range, &a.range) {
                    (Some(rb), Some(ra)) if rb != ra => {
                        let bounds = |consequence| HazardTold {
                            old: Some(rb.text(b.decimals)),
                            new: Some(ra.text(a.decimals)),
                            ..about(consequence, Aspect::Bounds)
                        };
                        // Decimal bounds compared at one scale.
                        let ((alo, ahi), (blo, bhi)) = (ra.at_scale(9), rb.at_scale(9));
                        if alo > blo
                            || ahi < bhi
                            || ra.min_excluded && !rb.min_excluded
                            || ra.max_excluded && !rb.max_excluded
                        {
                            put(Category::Data, bounds(C::MayNotFit));
                        }
                        if alo < blo
                            || ahi > bhi
                            || rb.min_excluded && !ra.min_excluded
                            || rb.max_excluded && !ra.max_excluded
                        {
                            put(Category::Behaviour, bounds(C::AcceptsMore));
                        }
                        if width(ra) > width(rb) {
                            put(
                                Category::Resources,
                                HazardTold {
                                    old: Some(width(rb).to_string()),
                                    new: Some(width(ra).to_string()),
                                    ..told(C::NeedsMemory)
                                },
                            );
                        }
                        ranges.push((at, rb.clone(), ra.clone()));
                    }
                    (Some(_), None) => {
                        put(Category::Safety, about(C::Unbounded, Aspect::Bounds));
                    }
                    // Where any value was allowed; a new type says it already.
                    (None, Some(ra)) if b.r#type == a.r#type => put(
                        Category::Data,
                        HazardTold {
                            new: Some(ra.text(a.decimals)),
                            ..about(C::MayNotFit, Aspect::Bounds)
                        },
                    ),
                    _ => {}
                }
                if b.initial != a.initial {
                    put(Category::Behaviour, told(C::StartsOtherwise));
                }
            }
            (ElementKind::Rule, Kind::Removed) => put(Category::Safety, told(C::RuleGone)),
            (ElementKind::Rule, Kind::Changed) => put(Category::Safety, told(C::RuleChanged)),
            // Of a class that is new too, nothing is stored yet.
            (ElementKind::Rule, Kind::Added) if class(old, owner).is_some() => {
                put(Category::Data, told(C::MayNotFit));
            }
            // Objects are stored in innermost states only.
            (ElementKind::State, Kind::Removed | Kind::Renamed) => {
                let was = i.before.as_ref().and_then(|b| state(c.old, &b.id));
                if was.is_none_or(|s| s.inner_initial.is_none()) {
                    put(Category::Data, told(C::Converted));
                }
            }
            (ElementKind::State, Kind::Added | Kind::Changed) => {
                let Some(now) = state(new, &e.id) else {
                    continue;
                };
                // The state around it held no others: an object could be in
                // it, and is in one of its inner states from now on.
                if let Some(around) = now.parent.as_ref().and_then(|p| state(old, p))
                    && around.inner_initial.is_none()
                    && state(new, &around.id)
                        .is_some_and(|p| p.inner_initial.as_ref() == Some(&now.id))
                {
                    put(
                        Category::Data,
                        HazardTold {
                            target: Some(around.name.clone()),
                            ..told(C::HoldsOthers)
                        },
                    );
                }
                if let Some(was) = state(old, &e.id)
                    && was.parent != now.parent
                {
                    let place =
                        |s: &Option<String>| s.as_ref().map(|p| names::last_segment(p).to_string());
                    put(
                        Category::Behaviour,
                        HazardTold {
                            old: place(&was.parent),
                            new: place(&now.parent),
                            ..told(C::FollowsOthers)
                        },
                    );
                }
            }
            // Of a state that is new too, nothing did otherwise before.
            (ElementKind::Action, Kind::Added | Kind::Changed | Kind::Removed)
                if nesting::state_of(old, &e.id).is_some() =>
            {
                put(Category::Behaviour, told(C::BehavesOtherwise));
            }
            (ElementKind::Transition, Kind::Removed) => {
                if let Some(t) = transition(old, &e.id) {
                    let Some((aspect, now)) = removed_transition(old, new, t) else {
                        continue;
                    };
                    let consequence = match aspect {
                        Aspect::Doing => C::BehavesOtherwise,
                        _ => C::NoLongerHappens,
                    };
                    put(
                        Category::Behaviour,
                        HazardTold {
                            target: Some(names::last_segment(&t.target).into()),
                            event: Some(names::words(&t.event.name)),
                            source: Some(names::last_segment(&t.source).into()),
                            old: Some(names::last_segment(&t.target).into()),
                            new: now,
                            ..about(consequence, aspect)
                        },
                    );
                }
            }
            (ElementKind::Transition, Kind::Changed) => {
                let (Some(b), Some(a)) = (transition(old, &e.id), transition(new, &e.id)) else {
                    continue;
                };
                let of = |told: HazardTold| HazardTold {
                    event: Some(names::words(&a.event.name)),
                    source: Some(names::last_segment(&a.source).into()),
                    target: Some(names::last_segment(&a.target).into()),
                    ..told
                };
                match (&b.guard, &a.guard) {
                    (Some(_), None) => put(Category::Safety, of(told(C::ConditionGone))),
                    (Some(x), Some(y)) if x != y => {
                        put(Category::Safety, of(compared(x, y, told)));
                    }
                    _ => {}
                }
                if b.effect != a.effect || b.updates != a.updates || b.calls != a.calls {
                    put(
                        Category::Behaviour,
                        of(about(C::BehavesOtherwise, Aspect::Doing)),
                    );
                }
                if b.event.params != a.event.params {
                    put(
                        Category::Interface,
                        of(about(C::CallsOtherwise, Aspect::Parameters)),
                    );
                }
            }
            (ElementKind::Literal, Kind::Removed | Kind::Renamed) => {
                put(Category::Data, told(C::Converted));
            }
            (ElementKind::Operation, Kind::Changed | Kind::Removed) => {
                put(
                    Category::Interface,
                    told(match i.kind {
                        Kind::Removed => C::Withdrawn,
                        _ => C::CallsOtherwise,
                    }),
                );
                // A case whose condition changed: how.
                let op = |m: &'_ Model| m.operations.iter().find(|o| o.id == e.id).cloned();
                if let (Some(b), Some(a)) = (op(old), op(new))
                    && b.cases.len() == a.cases.len()
                {
                    for (x, y) in b.cases.iter().zip(&a.cases) {
                        if let (Some(cx), Some(cy)) = (&x.condition, &y.condition)
                            && cx != cy
                            && guard_change(cx, cy).is_some()
                        {
                            let result = y.result.as_ref();
                            put(
                                Category::Safety,
                                HazardTold {
                                    aspect: Some(Aspect::Result),
                                    given: result.and_then(|r| qed_model::tuml::value_text(r).ok()),
                                    ..compared(cx, cy, told)
                                },
                            );
                        }
                    }
                }
            }
            (ElementKind::Query, Kind::Removed) => {
                put(Category::Interface, told(C::Withdrawn));
            }
            (ElementKind::Query, Kind::Changed) => {
                let q = |m: &'_ Model| m.queries.iter().find(|q| q.id == e.id).cloned();
                let (Some(b), Some(a)) = (q(old), q(new)) else {
                    continue;
                };
                let mut said = false;
                for pa in &a.params {
                    if let Some(pb) = b.params.iter().find(|p| p.name == pa.name)
                        && let (Some(rb), Some(ra)) = (&pb.range, &pa.range)
                        && rb != ra
                    {
                        put(
                            Category::Interface,
                            HazardTold {
                                parameter: Some(names::words(&pa.name)),
                                old: Some(rb.text(pb.decimals)),
                                new: Some(ra.text(pa.decimals)),
                                ..about(C::CallsOtherwise, Aspect::Parameters)
                            },
                        );
                        said = true;
                    }
                }
                if let (Some(cb), Some(ca)) = (&b.condition, &a.condition)
                    && cb != ca
                    && guard_change(cb, ca).is_some()
                {
                    put(
                        Category::Behaviour,
                        HazardTold {
                            aspect: Some(Aspect::Answer),
                            ..compared(cb, ca, told)
                        },
                    );
                    said = true;
                }
                if !said {
                    put(Category::Interface, told(C::CallsOtherwise));
                }
            }
            (ElementKind::Association | ElementKind::End, Kind::Removed | Kind::Changed) => {
                put(Category::Data, told(C::MayNotFit));
            }
            _ => {}
        }
    }
    for (at, rb, ra) in ranges {
        if let Some(h) = out.iter_mut().find(|h| h.item == at) {
            h.ranges = Some((rb, ra));
        }
    }
    out.sort_by_key(|h| h.category);
    out
}

/// The order to review changes in: by significance (the most serious
/// hazard on the element), with changes that mention one another kept
/// together (a state and the transitions into it, an attribute and the rule
/// on it), as review studies recommend (Fluri 2007, Baum 2019). Returns
/// indexes into `items`; every change appears once.
pub fn review_order(items: &[Item], hazards: &[Hazard]) -> Vec<usize> {
    let rank = |i: usize| {
        hazards
            .iter()
            .filter(|h| h.item == i)
            .map(|h| h.category as usize)
            .min()
            .unwrap_or(usize::MAX)
    };
    let text = |i: &Item| {
        let mut t = String::new();
        for e in [&i.before, &i.after].into_iter().flatten() {
            t += &e.text;
            t.push('\n');
        }
        t
    };
    let mentions = |t: &str, word: &str| !word.is_empty() && replace_word(t, word, "\u{0}") != t;
    // Union-find over "mentions".
    let mut group: Vec<usize> = (0..items.len()).collect();
    fn root(g: &mut [usize], mut x: usize) -> usize {
        while g[x] != x {
            g[x] = g[g[x]];
            x = g[x];
        }
        x
    }
    for (a, x) in items.iter().enumerate() {
        let tx = text(x);
        for (b, y) in items.iter().enumerate() {
            if a != b && x.element().owner == y.element().owner && mentions(&tx, &name(y.element()))
            {
                let (ra, rb) = (root(&mut group, a), root(&mut group, b));
                group[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let mut order: Vec<usize> = (0..items.len()).collect();
    let roots: Vec<usize> = (0..items.len()).map(|i| root(&mut group, i)).collect();
    let mut best = vec![usize::MAX; items.len()];
    for i in 0..items.len() {
        best[roots[i]] = best[roots[i]].min(rank(i));
    }
    order.sort_by_key(|&i| (best[roots[i]], roots[i], rank(i), i));
    order
}

/// `QED_HAZARDS=off`: reviews without hazards, in change-set order.
pub fn off() -> bool {
    std::env::var("QED_HAZARDS").as_deref() == Ok("off")
}

/// Counts per category: `🛡 safety 1 · 🗄 data 2`.
pub fn summary(hazards: &[Hazard]) -> String {
    let mut parts = Vec::new();
    for c in [
        Category::Safety,
        Category::Data,
        Category::Interface,
        Category::Behaviour,
        Category::Resources,
    ] {
        let n = hazards.iter().filter(|h| h.category == c).count();
        if n > 0 {
            parts.push(format!("{} {} {n}", c.icon(), c.words()));
        }
    }
    if parts.is_empty() {
        "no hazard found".into()
    } else {
        parts.join(" · ")
    }
}

/// Two ranges on one number line, `width` characters for the span of both:
/// before above, after below. A missing bound (`at least 0`) runs to the
/// end of the line.
pub fn number_line(before: &Range, after: &Range, width: usize) -> [String; 2] {
    let lo = before.min.min(after.min);
    let hi = before.max.max(after.max);
    let span = (hi - lo).max(1) as f64;
    let at = |v: i64| ((v - lo) as f64 / span * (width - 1) as f64).round() as usize;
    let line = |r: &Range, label: &str| {
        let a = if r.has_min() { at(r.min) } else { 0 };
        let b = if r.has_max() { at(r.max) } else { width - 1 };
        if r.unbounded.is_some() {
            let s: String = (0..width)
                .map(|i| if i >= a && i <= b { '━' } else { '·' })
                .collect();
            return format!("{label} {s} {}", r.text(None));
        }
        let mut s = String::new();
        for i in 0..width {
            s.push(if i == a || i == b {
                '┃'
            } else if i > a && i < b {
                '━'
            } else {
                '·'
            });
        }
        format!("{label} {s} {} to {}", r.min, r.max)
    };
    [line(before, "before"), line(after, "after ")]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::compare;
    use qed_model::tuml;

    /// The pump without its requirements: these tests edit its text, and
    /// the requirements would name what they rename or remove.
    static PUMP: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let text = include_str!("../../../model/domain/pump.tuml");
        let end = text.find("\nRequirement ").map_or(text.len(), |i| i + 1);
        text[..end].to_string()
    });

    fn of(new: &str) -> Vec<Hazard> {
        let (o, n) = (tuml::parse(&PUMP).unwrap(), tuml::parse(new).unwrap());
        hazards(&compare(&o, &n).unwrap())
    }

    #[test]
    fn a_narrowed_range_is_a_data_hazard() {
        let new = PUMP.replace(
            "rate: integer from 0 to 1200",
            "rate: integer from 0 to 900",
        );
        let h = of(&new);
        assert_eq!(h.len(), 1, "{h:#?}");
        assert_eq!(h[0].category, Category::Data);
        assert!(
            h[0].sentence
                .starts_with("narrows the range of the rate of Pump")
        );
        assert!(h[0].ranges.is_some());
        assert_eq!(summary(&h), "🗄 data 1");
    }

    #[test]
    fn widening_past_a_byte_costs_resources() {
        let new = PUMP.replace(
            "alarm count: integer from 0 to 9",
            "alarm count: integer from 0 to 300",
        );
        let h = of(&new);
        let cats: Vec<Category> = h.iter().map(|h| h.category).collect();
        assert_eq!(cats, [Category::Behaviour, Category::Resources], "{h:#?}");
        assert!(h[1].sentence.contains("needs 2 bytes instead of 1"));
    }

    #[test]
    fn a_removed_rule_is_a_safety_hazard_first() {
        let new = PUMP.replace(
            "Rule \"never more than programmed\" for a Pump:\n  the delivered plus the remaining is at most 5000.\n",
            "",
        );
        let h = of(&new);
        assert_eq!(h[0].category, Category::Safety, "{h:#?}");
        assert!(
            h[0].sentence
                .starts_with("removes the rule \"never more than programmed\"")
        );
    }

    #[test]
    fn refunds_are_reviewed_by_significance_with_dependents_together() {
        let shop = include_str!("../../../model/domain/shop.tuml");
        let refunds = include_str!("../../../model/fixtures/shop-refunds.tuml");
        let (o, n) = (tuml::parse(shop).unwrap(), tuml::parse(refunds).unwrap());
        let c = compare(&o, &n).unwrap();
        let items = &c.items;
        let order: Vec<&str> = review_order(items, &hazards(&c))
            .into_iter()
            .map(|i| items[i].sentence.as_str())
            .collect();
        assert_eq!(
            order,
            [
                "add the attribute refunded amount to Order",
                "add the rule \"refund within payment\" to Order",
                "add the state Refunded to Order",
                "add the transition \"on refund with amount (decimal), Paid becomes Refunded\" to Order",
                // Not related to the refund: after it.
                "remove the transition \"on cancel, Placed becomes Cancelled\" from Order",
            ]
        );
    }

    #[test]
    fn number_lines_share_one_scale() {
        let [b, a] = number_line(&Range::whole(0, 1200), &Range::whole(0, 1500), 11);
        assert_eq!(b, "before ┃━━━━━━━┃·· 0 to 1200");
        assert_eq!(a, "after  ┃━━━━━━━━━┃ 0 to 1500");
    }

    #[test]
    fn hazards_say_what_changed_in_a_condition_or_a_target() {
        let says = |from: &str, to: &str| -> Vec<String> {
            let new = PUMP.replacen(from, to, 1);
            assert_ne!(new, *PUMP, "{from}");
            of(&new).into_iter().map(|h| h.sentence).collect()
        };
        assert_eq!(
            says("Running becomes Paused", "Running becomes Idle"),
            ["Pump: on pause, Running now becomes Idle instead of Paused"]
        );
        let reversed = says("remaining is greater than 100", "remaining is at most 100");
        assert!(
            reversed[0].ends_with(
                "reversed: \"the remaining is at most 100\" instead of \"the remaining is greater than 100\""
            ),
            "{reversed:?}"
        );
        let weaker = says(
            "remaining is greater than 100",
            "remaining is greater than 99",
        );
        assert!(weaker[0].contains(": weaker: "), "{weaker:?}");
        let stronger = says("alarm count is less than 9", "alarm count is less than 8");
        assert!(stronger[0].contains(": stronger: "), "{stronger:?}");
    }

    /// A value less protected than before is what a reviewer must see first.
    #[test]
    fn a_mark_removed_is_a_safety_hazard() {
        let model = |mark: &str| {
            let text = format!(
                "Model M, version 1.\n\nA Box has:\n  - code: text of at most 9 characters{mark}\n"
            );
            tuml::parse(&text).unwrap()
        };
        let of = |a: &str, b: &str| {
            let (old, new) = (model(a), model(b));
            let found = hazards(&compare(&old, &new).unwrap());
            found.first().map(|h| h.category)
        };
        let (personal, secret) = (", personal data", ", secret");
        assert_eq!(of(personal, ""), Some(Category::Safety));
        assert_eq!(of(secret, ""), Some(Category::Safety));
        assert_eq!(of(secret, personal), Some(Category::Safety));
        assert_eq!(of("", secret), Some(Category::Data));
        assert_eq!(of("", personal), None);
    }
}
