//! Hazards of a change: what a reviewer must check, named, with a category,
//! from typed rules (one per kind of change and kind of element, as Briand
//! 2006 and Lehnert 2013 type change impact), not from a score. A risk
//! matrix or a single number mis-ranks (Cox 2008) and colour alone biases;
//! so each hazard is a sentence with a category word, counted per category.

use qed_model::ir::{Attribute, Class, Expr, Model, Range, Sensitivity, Transition, TypeRef};
use qed_model::library::{Consequence, Strictness};
use qed_model::tuml::names::replace_word;
use qed_model::tuml::{ElementKind, names};

use crate::changes::{Comparison, Item, Kind, name};
use crate::differences::of_conditions;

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
    /// What it is, for whoever tells it in other words.
    pub fact: Fact,
    /// The change it is of, by its place in the change set.
    pub item: usize,
    /// The element, as its IR identifier.
    pub element: String,
    pub sentence: String,
    /// A range before and after, for a number line.
    pub ranges: Option<(Range, Range)>,
}

/// A hazard without words: what may come of the change, what of the element
/// it is about, and what that was and is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fact {
    pub consequence: Consequence,
    /// By its name in the metamodel (`range`, `guard`), as a difference says
    /// it.
    pub property: Option<&'static str>,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl From<Consequence> for Fact {
    fn from(consequence: Consequence) -> Fact {
        Fact {
            consequence,
            property: None,
            before: None,
            after: None,
        }
    }
}

/// A consequence, and what of the element it is about.
fn of(consequence: Consequence, property: &'static str) -> Fact {
    Fact {
        property: Some(property),
        ..consequence.into()
    }
}

impl Fact {
    fn becomes(mut self, before: impl ToString, after: impl ToString) -> Fact {
        self.before = Some(before.to_string());
        self.after = Some(after.to_string());
        self
    }

    fn was(mut self, before: impl ToString) -> Fact {
        self.before = Some(before.to_string());
        self
    }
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
fn marks(before: &Attribute, after: &Attribute, what: &str) -> Option<(Category, Fact, String)> {
    use Sensitivity::{Personal, Secret};
    match (&before.sensitivity, &after.sensitivity) {
        (Some(Secret), after @ (None | Some(Personal))) => Some((
            Category::Safety,
            match after {
                Some(_) => {
                    of(Consequence::Exposed, "sensitivity").becomes("secret", "personal data")
                }
                None => of(Consequence::Exposed, "sensitivity").was("secret"),
            },
            format!("{what} is no longer a secret: it is stored as it is and given back"),
        )),
        (Some(Personal), None) => Some((
            Category::Safety,
            of(Consequence::Exposed, "sensitivity").was("personal data"),
            format!(
                "{what} is no longer marked as personal data: it may appear in logs and errors"
            ),
        )),
        (None | Some(Personal), Some(Secret)) => Some((
            Category::Data,
            of(Consequence::Converted, "sensitivity"),
            format!(
                "makes a secret of {what}: stored values need replacing by hashes, and clients no longer get it back"
            ),
        )),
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

fn the(e: &str) -> String {
    format!("the {}", names::words(names::last_segment(e)))
}

/// What a removed transition changes: the event goes elsewhere (a new
/// transition from the same state on the same event), or is no longer
/// accepted in that state.
fn removed_transition(old: &Model, new: &Model, owner: &str, t: &Transition) -> (Fact, String) {
    let (event, from) = (names::words(&t.event.name), names::last_segment(&t.source));
    let same = |m: &Model| -> Vec<Transition> {
        m.classes
            .iter()
            .filter_map(|c| c.statemachine.as_ref())
            .flat_map(|m| m.transitions.iter())
            .filter(|u| u.source == t.source && u.event.name == t.event.name)
            .cloned()
            .collect()
    };
    let before = same(old);
    let added: Vec<Transition> = same(new)
        .into_iter()
        .filter(|u| !before.iter().any(|b| b.id == u.id))
        .collect();
    let to = names::last_segment(&t.target);
    let gone = |property| of(Consequence::NoLongerHappens, property);
    match added.as_slice() {
        [u] => {
            let now = names::last_segment(&u.target);
            (
                gone("target").becomes(to, now),
                format!("{owner}: on {event}, {from} now becomes {now} instead of {to}"),
            )
        }
        _ if !same(new).is_empty() => (
            gone("target").was(to),
            format!("{owner}: on {event}, {from} no longer becomes {to}"),
        ),
        _ => (
            gone("event").was(to),
            format!("{owner}: the event {event} is no longer accepted in {from}"),
        ),
    }
}

/// How a condition changed when one comparison in it did: reversed, or so
/// that more (weaker) or fewer (stronger) values pass. None when more
/// changed, or another value is compared.
fn guard_change(before: &Expr, after: &Expr) -> Option<(Fact, String)> {
    let all = of_conditions(before, after);
    let [d] = all.as_slice() else {
        return None;
    };
    let (b, a) = (d.old.as_ref()?, d.new.as_ref()?);
    if b.subject.is_none() || b.subject != a.subject || b.relation.is_none() {
        return None;
    }
    let texts = format!("\"{}\" instead of \"{}\"", a.text, b.text);
    let fact = |c| of(c, "guard").becomes(&b.text, &a.text);
    Some(match d.effect {
        Some(Strictness::Opposite) => (
            fact(Consequence::ConditionReversed),
            format!("reversed: {texts}"),
        ),
        Some(Strictness::Looser) => (
            fact(Consequence::ConditionWeaker),
            format!("weaker: {texts} lets more values through"),
        ),
        Some(Strictness::Stricter) => (
            fact(Consequence::ConditionStricter),
            format!("stronger: {texts} lets fewer values through"),
        ),
        None => (fact(Consequence::ConditionChanged), texts),
    })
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
    let (old, new) = (&c.followed, c.new);
    let mut out: Vec<Hazard> = Vec::new();
    let item = std::cell::Cell::new(0);
    let mut put = |category, fact: Fact, sentence: String| {
        out.push(Hazard {
            category,
            fact,
            item: item.get(),
            element: c.items[item.get()].element().id.clone(),
            sentence,
            ranges: None,
        });
    };
    let mut ranges = Vec::new();
    for (at, i) in c.items.iter().enumerate() {
        item.set(at);
        let e = i.current();
        let owner = e.owner.as_str();
        match (e.kind, i.kind) {
            (ElementKind::Class, Kind::Removed) => put(
                Category::Data,
                Consequence::Lost.into(),
                format!("removes the class {}: its stored objects are lost", e.id),
            ),
            (ElementKind::Class, Kind::Renamed) => put(
                Category::Interface,
                Consequence::Renamed.into(),
                format!(
                    "renames the class {}: its API and its table change too",
                    i.before.as_ref().map_or("", |b| b.id.as_str())
                ),
            ),
            (ElementKind::Right, Kind::Added | Kind::Changed) => put(
                Category::Safety,
                Consequence::MayDoMore.into(),
                format!("changes what {owner} may do: check that it is not more than it needs"),
            ),
            (ElementKind::Right, Kind::Removed) => put(
                Category::Interface,
                Consequence::Withdrawn.into(),
                format!("takes a right from {owner}: what it could do is refused"),
            ),
            (ElementKind::Actor, Kind::Changed) => put(
                Category::Safety,
                Consequence::MayDoMore.into(),
                format!("changes who is {owner}, and so who has its rights"),
            ),
            (ElementKind::Attribute, Kind::Removed) if stored(old, owner) => put(
                Category::Data,
                Consequence::Lost.into(),
                format!(
                    "removes {} of {owner}: its stored values are lost",
                    the(&e.id)
                ),
            ),
            (ElementKind::Attribute, Kind::Added) => {
                // Of a class that is new too, nothing is stored yet.
                if let Some(a) = attr(new, &e.id)
                    && class(old, owner).is_some()
                    && a.initial.is_none()
                    && a.multiplicity.lower > 0
                    && !matches!(a.r#type, TypeRef::ClassTypeRef { .. })
                {
                    put(
                        Category::Data,
                        Consequence::Missing.into(),
                        format!(
                            "adds {} to {owner} without an initial value: existing {owner} objects need one",
                            the(&e.id)
                        ),
                    );
                }
            }
            (ElementKind::Attribute, Kind::Renamed | Kind::Moved) => put(
                Category::Interface,
                Consequence::Renamed.into(),
                format!(
                    "{} {} of {}: the API field and the stored column change too",
                    if i.kind == Kind::Renamed {
                        "renames"
                    } else {
                        "moves"
                    },
                    name(i.before.as_ref().unwrap_or(e)),
                    i.before.as_ref().map_or(owner, |b| b.owner.as_str())
                ),
            ),
            (ElementKind::Attribute, Kind::Changed) => {
                let (Some(b), Some(a)) = (attr(old, &e.id), attr(new, &e.id)) else {
                    continue;
                };
                let what = format!("{} of {owner}", the(&e.id));
                if b.r#type != a.r#type || b.kind != a.kind {
                    put(
                        Category::Data,
                        of(Consequence::Converted, "type"),
                        format!("changes the type of {what}: stored values need converting"),
                    );
                }
                if let Some((category, fact, sentence)) = marks(b, a, &what) {
                    put(category, fact, sentence);
                }
                if b.multiplicity != a.multiplicity || b.length != a.length {
                    put(
                        Category::Data,
                        of(Consequence::MayNotFit, "multiplicity"),
                        format!(
                            "changes how many values or characters {what} holds: stored values may not fit"
                        ),
                    );
                }
                match (&b.range, &a.range) {
                    (Some(rb), Some(ra)) if rb != ra => {
                        // Decimal bounds compared at one scale.
                        let ((alo, ahi), (blo, bhi)) = (ra.at_scale(9), rb.at_scale(9));
                        if alo > blo
                            || ahi < bhi
                            || ra.min_excluded && !rb.min_excluded
                            || ra.max_excluded && !rb.max_excluded
                        {
                            put(
                                Category::Data,
                                of(Consequence::MayNotFit, "range")
                                    .becomes(rb.text(b.decimals), ra.text(a.decimals)),
                                format!(
                                    "narrows the range of {what}: stored values outside it need converting, and events with them are refused"
                                ),
                            );
                        }
                        if alo < blo
                            || ahi > bhi
                            || rb.min_excluded && !ra.min_excluded
                            || rb.max_excluded && !ra.max_excluded
                        {
                            put(
                                Category::Behaviour,
                                of(Consequence::AcceptsMore, "range")
                                    .becomes(rb.text(b.decimals), ra.text(a.decimals)),
                                format!(
                                    "widens the range of {what}: values never seen before are accepted"
                                ),
                            );
                        }
                        if width(ra) > width(rb) {
                            put(
                                Category::Resources,
                                of(Consequence::NeedsMemory, "range").becomes(width(rb), width(ra)),
                                format!(
                                    "{what} needs {} bytes instead of {} on fixed-size targets",
                                    width(ra),
                                    width(rb)
                                ),
                            );
                        }
                        ranges.push((at, rb.clone(), ra.clone()));
                    }
                    (Some(_), None) => put(
                        Category::Safety,
                        of(Consequence::Unbounded, "range"),
                        format!("removes the range of {what}: nothing bounds its values any more"),
                    ),
                    _ => {}
                }
                if b.initial != a.initial {
                    put(
                        Category::Behaviour,
                        of(Consequence::StartsOtherwise, "initial"),
                        format!(
                            "changes the initial value of {what}: new objects start differently"
                        ),
                    );
                }
            }
            (ElementKind::Rule, Kind::Removed) => put(
                Category::Safety,
                Consequence::RuleGone.into(),
                format!(
                    "removes the rule {} of {owner}: what it guaranteed is no longer checked",
                    name(e)
                ),
            ),
            (ElementKind::Rule, Kind::Changed) => put(
                Category::Safety,
                Consequence::RuleChanged.into(),
                format!(
                    "changes the rule {} of {owner}: check that it is not weaker",
                    name(e)
                ),
            ),
            // Of a class that is new too, nothing is stored yet.
            (ElementKind::Rule, Kind::Added) if class(old, owner).is_some() => put(
                Category::Data,
                Consequence::MayNotFit.into(),
                format!(
                    "adds the rule {} to {owner}: stored objects may break it",
                    name(e)
                ),
            ),
            (ElementKind::State, Kind::Removed) => put(
                Category::Data,
                Consequence::Converted.into(),
                format!(
                    "removes the state {} of {owner}: stored objects in it need another state",
                    names::last_segment(&e.id)
                ),
            ),
            (ElementKind::State, Kind::Renamed) => put(
                Category::Data,
                Consequence::Converted.into(),
                format!(
                    "renames the state {} of {owner}: stored states need converting",
                    i.before.as_ref().map_or("", |b| names::last_segment(&b.id))
                ),
            ),
            (ElementKind::Transition, Kind::Removed) => {
                if let Some(t) = transition(old, &e.id) {
                    let (fact, sentence) = removed_transition(old, new, owner, t);
                    put(Category::Behaviour, fact, sentence);
                }
            }
            (ElementKind::Transition, Kind::Changed) => {
                let (Some(b), Some(a)) = (transition(old, &e.id), transition(new, &e.id)) else {
                    continue;
                };
                let what = format!(
                    "the transition on {} from {} to {} of {owner}",
                    names::words(&a.event.name),
                    names::last_segment(&a.source),
                    names::last_segment(&a.target)
                );
                match (&b.guard, &a.guard) {
                    (Some(_), None) => put(
                        Category::Safety,
                        of(Consequence::ConditionGone, "guard"),
                        format!("removes the condition of {what}: it now happens always"),
                    ),
                    (Some(x), Some(y)) if x != y => {
                        let (fact, how) = guard_change(x, y).unwrap_or((
                            of(Consequence::ConditionChanged, "guard"),
                            "check that it is not weaker".into(),
                        ));
                        put(
                            Category::Safety,
                            fact,
                            format!("changes the condition of {what}: {how}"),
                        );
                    }
                    _ => {}
                }
                if b.effect != a.effect || b.updates != a.updates || b.calls != a.calls {
                    put(
                        Category::Behaviour,
                        of(Consequence::BehavesOtherwise, "effect"),
                        format!("changes what {what} does"),
                    );
                }
                if b.event.params != a.event.params {
                    put(
                        Category::Interface,
                        of(Consequence::CallsOtherwise, "params"),
                        format!(
                            "changes the parameters of the event {}: clients send other values",
                            names::words(&a.event.name)
                        ),
                    );
                }
            }
            (ElementKind::Literal, Kind::Removed | Kind::Renamed) => put(
                Category::Data,
                Consequence::Converted.into(),
                format!(
                    "{} the value {} of {owner}: stored values need converting",
                    if i.kind == Kind::Removed {
                        "removes"
                    } else {
                        "renames"
                    },
                    i.before.as_ref().map_or("", |b| names::last_segment(&b.id))
                ),
            ),
            (ElementKind::Operation, Kind::Changed | Kind::Removed) => {
                put(
                    Category::Interface,
                    if i.kind == Kind::Removed {
                        Consequence::Withdrawn.into()
                    } else {
                        Consequence::CallsOtherwise.into()
                    },
                    format!(
                        "{} the operation {}: every library that implements it must follow",
                        if i.kind == Kind::Removed {
                            "removes"
                        } else {
                            "changes"
                        },
                        name(e)
                    ),
                );
                // A case whose condition changed: how.
                let op = |m: &'_ Model| m.operations.iter().find(|o| o.id == e.id).cloned();
                if let (Some(b), Some(a)) = (op(old), op(new))
                    && b.cases.len() == a.cases.len()
                {
                    for (x, y) in b.cases.iter().zip(&a.cases) {
                        if let (Some(cx), Some(cy)) = (&x.condition, &y.condition)
                            && cx != cy
                            && let Some((fact, how)) = guard_change(cx, cy)
                        {
                            let gives = y
                                .result
                                .as_ref()
                                .and_then(|r| qed_model::tuml::value_text(r).ok())
                                .map_or_else(|| "refuses".to_string(), |v| format!("gives {v}"));
                            put(
                                Category::Safety,
                                fact,
                                format!("changes when the operation {} {gives}: {how}", name(e)),
                            );
                        }
                    }
                }
            }
            (ElementKind::Query, Kind::Removed) => put(
                Category::Interface,
                Consequence::Withdrawn.into(),
                format!(
                    "removes the query {}: whoever calls it no longer gets an answer",
                    names::words(names::last_segment(&e.id))
                ),
            ),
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
                            of(Consequence::CallsOtherwise, "params")
                                .becomes(rb.text(pb.decimals), ra.text(pa.decimals)),
                            format!(
                                "the query {} accepts the {} {} instead of {}",
                                names::words(names::last_segment(&e.id)),
                                names::words(&pa.name),
                                ra.text(pa.decimals),
                                rb.text(pb.decimals)
                            ),
                        );
                        said = true;
                    }
                }
                if let (Some(cb), Some(ca)) = (&b.condition, &a.condition)
                    && cb != ca
                    && let Some((guard, how)) = guard_change(cb, ca)
                {
                    put(
                        Category::Behaviour,
                        Fact {
                            consequence: Consequence::BehavesOtherwise,
                            property: Some("condition"),
                            ..guard
                        },
                        format!(
                            "the query {} answers differently: {how}",
                            names::words(names::last_segment(&e.id))
                        ),
                    );
                    said = true;
                }
                if !said {
                    put(
                        Category::Interface,
                        Consequence::CallsOtherwise.into(),
                        format!(
                            "changes the query {}: whoever calls it gets other answers",
                            names::words(names::last_segment(&e.id))
                        ),
                    );
                }
            }
            (ElementKind::Association | ElementKind::End, Kind::Removed | Kind::Changed) => put(
                Category::Data,
                Consequence::MayNotFit.into(),
                format!(
                    "{} the association {}: stored links may not fit",
                    if i.kind == Kind::Removed {
                        "removes"
                    } else {
                        "changes"
                    },
                    owner
                ),
            ),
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
