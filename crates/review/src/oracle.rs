//! The sentences as Rust wrote them before the grammar did (step 64e): the
//! oracle of the test that compares the two on every change there is. Only
//! the tests compile it.

use qed_model::ir::{Attribute, Class, Expr, Model, Range, Sensitivity, Transition, TypeRef};
use qed_model::library::Strictness;
use qed_model::tuml::{Element, ElementKind, names};

use crate::changes::{Comparison, Item, Kind, differing, name};
use crate::differences::of_conditions;
use crate::risk::Category;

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
fn marks(before: &Attribute, after: &Attribute, what: &str) -> Option<(Category, String)> {
    use Sensitivity::{Personal, Secret};
    match (&before.sensitivity, &after.sensitivity) {
        (Some(Secret), None | Some(Personal)) => Some((
            Category::Safety,
            format!("{what} is no longer a secret: it is stored as it is and given back"),
        )),
        (Some(Personal), None) => Some((
            Category::Safety,
            format!(
                "{what} is no longer marked as personal data: it may appear in logs and errors"
            ),
        )),
        (None | Some(Personal), Some(Secret)) => Some((
            Category::Data,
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
fn removed_transition(old: &Model, new: &Model, owner: &str, t: &Transition) -> String {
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
    match added.as_slice() {
        [u] => format!(
            "{owner}: on {event}, {from} now becomes {} instead of {to}",
            names::last_segment(&u.target)
        ),
        _ if !same(new).is_empty() => {
            format!("{owner}: on {event}, {from} no longer becomes {to}")
        }
        _ => format!("{owner}: the event {event} is no longer accepted in {from}"),
    }
}

/// How a condition changed when one comparison in it did: reversed, or so
/// that more (weaker) or fewer (stronger) values pass. None when more
/// changed, or another value is compared.
fn guard_change(before: &Expr, after: &Expr) -> Option<String> {
    let all = of_conditions(before, after);
    let [d] = all.as_slice() else {
        return None;
    };
    let (b, a) = (d.old.as_ref()?, d.new.as_ref()?);
    if b.subject.is_none() || b.subject != a.subject || b.relation.is_none() {
        return None;
    }
    let texts = format!("\"{}\" instead of \"{}\"", a.text, b.text);
    Some(match d.effect {
        Some(Strictness::Opposite) => format!("reversed: {texts}"),
        Some(Strictness::Looser) => format!("weaker: {texts} lets more values through"),
        Some(Strictness::Stricter) => format!("stronger: {texts} lets fewer values through"),
        None => texts,
    })
}

/// The category and the sentence of every hazard, in their order.
pub fn hazards(c: &Comparison<'_>) -> Vec<(Category, String)> {
    // An element of both states has one identifier in these two.
    let (old, new) = (&c.followed, c.new);
    let mut out: Vec<(Category, String)> = Vec::new();
    let mut put = |category, sentence: String| out.push((category, sentence));
    for i in &c.items {
        let e = i.current();
        let owner = e.owner.as_str();
        match (e.kind, i.kind) {
            (ElementKind::Class, Kind::Removed) => put(
                Category::Data,
                format!("removes the class {}: its stored objects are lost", e.id),
            ),
            (ElementKind::Class, Kind::Renamed) => put(
                Category::Interface,
                format!(
                    "renames the class {}: its API and its table change too",
                    i.before.as_ref().map_or("", |b| b.id.as_str())
                ),
            ),
            (ElementKind::Right, Kind::Added | Kind::Changed) => put(
                Category::Safety,
                format!("changes what {owner} may do: check that it is not more than it needs"),
            ),
            (ElementKind::Right, Kind::Removed) => put(
                Category::Interface,
                format!("takes a right from {owner}: what it could do is refused"),
            ),
            (ElementKind::Actor, Kind::Changed) => put(
                Category::Safety,
                format!("changes who is {owner}, and so who has its rights"),
            ),
            (ElementKind::Attribute, Kind::Removed) if stored(old, owner) => put(
                Category::Data,
                format!(
                    "removes {} of {owner}: its stored values are lost",
                    the(&e.id)
                ),
            ),
            (ElementKind::Attribute, Kind::Added) => {
                if let Some(a) = attr(new, &e.id)
                    && class(old, owner).is_some()
                    && a.initial.is_none()
                    && a.multiplicity.lower > 0
                    && !matches!(a.r#type, TypeRef::ClassTypeRef { .. })
                {
                    put(
                        Category::Data,
                        format!(
                            "adds {} to {owner} without an initial value: existing {owner} objects need one",
                            the(&e.id)
                        ),
                    );
                }
            }
            (ElementKind::Attribute, Kind::Renamed | Kind::Moved) => put(
                Category::Interface,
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
                        format!("changes the type of {what}: stored values need converting"),
                    );
                }
                if let Some((category, sentence)) = marks(b, a, &what) {
                    put(category, sentence);
                }
                if b.multiplicity != a.multiplicity
                    || b.length != a.length
                    || a.minimum_length > b.minimum_length
                {
                    put(
                        Category::Data,
                        format!(
                            "changes how many values or characters {what} holds: stored values may not fit"
                        ),
                    );
                }
                if a.format.is_some() && a.format != b.format {
                    put(
                        Category::Data,
                        format!(
                            "changes the form that {what} is written in: stored values may not fit"
                        ),
                    );
                }
                match (&b.range, &a.range) {
                    (None, Some(_)) if b.r#type == a.r#type => put(
                        Category::Data,
                        format!(
                            "narrows the range of {what}: stored values outside it need converting, and events with them are refused"
                        ),
                    ),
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
                                format!(
                                    "widens the range of {what}: values never seen before are accepted"
                                ),
                            );
                        }
                        if width(ra) > width(rb) {
                            put(
                                Category::Resources,
                                format!(
                                    "{what} needs {} bytes instead of {} on fixed-size targets",
                                    width(ra),
                                    width(rb)
                                ),
                            );
                        }
                    }
                    (Some(_), None) => put(
                        Category::Safety,
                        format!("removes the range of {what}: nothing bounds its values any more"),
                    ),
                    _ => {}
                }
                if b.initial != a.initial {
                    put(
                        Category::Behaviour,
                        format!(
                            "changes the initial value of {what}: new objects start differently"
                        ),
                    );
                }
            }
            (ElementKind::Rule, Kind::Removed) => put(
                Category::Safety,
                format!(
                    "removes the rule {} of {owner}: what it guaranteed is no longer checked",
                    name(e)
                ),
            ),
            (ElementKind::Rule, Kind::Changed) => put(
                Category::Safety,
                format!(
                    "changes the rule {} of {owner}: check that it is not weaker",
                    name(e)
                ),
            ),
            (ElementKind::Rule, Kind::Added) if class(old, owner).is_some() => put(
                Category::Data,
                format!(
                    "adds the rule {} to {owner}: stored objects may break it",
                    name(e)
                ),
            ),
            (ElementKind::State, Kind::Removed | Kind::Renamed)
                if holds_others(c.old, &i.before.as_ref().unwrap().id) => {}
            (ElementKind::State, Kind::Removed) => put(
                Category::Data,
                format!(
                    "removes the state {} of {owner}: stored objects in it need another state",
                    names::last_segment(&e.id)
                ),
            ),
            (ElementKind::State, Kind::Added | Kind::Changed) => {
                let of = |m: &'_ Model, id: &str| {
                    let machines = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
                    machines
                        .flat_map(|sm| &sm.states)
                        .find(|s| s.id == id)
                        .cloned()
                };
                let Some(now) = of(new, &e.id) else { continue };
                // The state around it held no others: an object could be in
                // it, and is in one of its inner states from now on.
                if let Some(around) = now.parent.as_ref().and_then(|p| of(old, p))
                    && around.inner_initial.is_none()
                    && of(new, &around.id)
                        .is_some_and(|p| p.inner_initial.as_ref() == Some(&now.id))
                {
                    put(
                        Category::Data,
                        format!(
                            "puts states inside {} of {owner}: stored objects in {} need to be in one of them",
                            around.name, around.name
                        ),
                    );
                }
                if let Some(was) = of(old, &e.id)
                    && was.parent != now.parent
                {
                    let place = |s: &Option<String>| {
                        s.as_ref().map_or("the machine itself".to_string(), |p| {
                            names::last_segment(p).to_string()
                        })
                    };
                    put(
                        Category::Behaviour,
                        format!(
                            "moves the state {} of {owner} from {} to {}: objects in it follow the transitions of the states around it",
                            now.name,
                            place(&was.parent),
                            place(&now.parent)
                        ),
                    );
                }
            }
            (ElementKind::Action, Kind::Added | Kind::Changed | Kind::Removed)
                if crate::nesting::state_of(old, &e.id).is_some() =>
            {
                let what = names::last_segment(&e.id).trim_end_matches(']');
                let what = what.split('[').next_back().unwrap_or(what);
                put(
                    Category::Behaviour,
                    format!(
                        "changes what {what} does, in every transition that does so in {owner}"
                    ),
                );
            }
            (ElementKind::State, Kind::Renamed) => put(
                Category::Data,
                format!(
                    "renames the state {} of {owner}: stored states need converting",
                    i.before.as_ref().map_or("", |b| names::last_segment(&b.id))
                ),
            ),
            (ElementKind::Transition, Kind::Removed) => {
                if let Some(t) = transition(old, &e.id) {
                    put(Category::Behaviour, removed_transition(old, new, owner, t));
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
                        format!("removes the condition of {what}: it now happens always"),
                    ),
                    (Some(x), Some(y)) if x != y => put(
                        Category::Safety,
                        match guard_change(x, y) {
                            Some(how) => format!("changes the condition of {what}: {how}"),
                            None => format!(
                                "changes the condition of {what}: check that it is not weaker"
                            ),
                        },
                    ),
                    _ => {}
                }
                if b.effect != a.effect || b.updates != a.updates || b.calls != a.calls {
                    put(Category::Behaviour, format!("changes what {what} does"));
                }
                if b.event.params != a.event.params {
                    put(
                        Category::Interface,
                        format!(
                            "changes the parameters of the event {}: clients send other values",
                            names::words(&a.event.name)
                        ),
                    );
                }
            }
            (ElementKind::Literal, Kind::Removed | Kind::Renamed) => put(
                Category::Data,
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
                            && let Some(how) = guard_change(cx, cy)
                        {
                            let gives = y
                                .result
                                .as_ref()
                                .and_then(|r| qed_model::tuml::value_text(r).ok())
                                .map_or_else(|| "refuses".to_string(), |v| format!("gives {v}"));
                            put(
                                Category::Safety,
                                format!("changes when the operation {} {gives}: {how}", name(e)),
                            );
                        }
                    }
                }
            }
            (ElementKind::Query, Kind::Removed) => put(
                Category::Interface,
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
                    && let Some(how) = guard_change(cb, ca)
                {
                    put(
                        Category::Behaviour,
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
                        format!(
                            "changes the query {}: whoever calls it gets other answers",
                            names::words(names::last_segment(&e.id))
                        ),
                    );
                }
            }
            (ElementKind::Association | ElementKind::End, Kind::Removed | Kind::Changed) => put(
                Category::Data,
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
    out.sort_by_key(|h| h.0);
    out
}

fn holds_others(m: &Model, id: &str) -> bool {
    let machines = m.classes.iter().filter_map(|c| c.statemachine.as_ref());
    let mut states = machines.flat_map(|sm| &sm.states);
    states.any(|s| s.id == id && s.inner_initial.is_some())
}

fn where_(owner: &str) -> String {
    if owner.is_empty() {
        "the model".into()
    } else {
        owner.to_string()
    }
}

fn sentence(kind: Kind, before: Option<&Element>, after: Option<&Element>) -> String {
    let e = after.or(before).expect("an element");
    let what = e.kind.words();
    let label = |e: &Element| match e.kind {
        // A transition by its event and states; its guard and effects are
        // in the diff.
        ElementKind::Transition => {
            let n = name(e);
            let short = n.split(" if ").next().unwrap_or(&n);
            let short = short.split(", then ").next().unwrap_or(short);
            format!("\"{short}\"")
        }
        ElementKind::Action => format!("\"{}\"", name(e)),
        _ => name(e),
    };
    match (kind, before, after) {
        (Kind::Added, _, Some(a))
            if a.owner.is_empty() || a.owner == names::last_segment(&a.id) =>
        {
            format!("add the {what} {}", label(a))
        }
        (Kind::Added, _, Some(a)) => format!("add the {what} {} to {}", label(a), a.owner),
        (Kind::Removed, Some(b), _)
            if b.owner.is_empty() || b.owner == names::last_segment(&b.id) =>
        {
            format!("remove the {what} {}", label(b))
        }
        (Kind::Removed, Some(b), _) => format!("remove the {what} {} from {}", label(b), b.owner),
        (Kind::Renamed, Some(b), Some(a)) if a.owner == names::last_segment(&a.id) => {
            format!("rename the {what} {} to {}", label(b), label(a))
        }
        (Kind::Renamed, Some(b), Some(a)) => {
            format!(
                "rename the {what} {} of {} to {}",
                label(b),
                where_(&a.owner),
                label(a)
            )
        }
        (Kind::Moved, Some(b), Some(a)) => format!(
            "move the {what} {} from {} to {}",
            label(a),
            where_(&b.owner),
            where_(&a.owner)
        ),
        (Kind::Changed, Some(b), Some(a))
            if b.text == a.text && a.owner == names::last_segment(&a.id) =>
        {
            format!("reword the description of the {what} {}", label(a))
        }
        (Kind::Changed, Some(b), Some(a)) if b.text == a.text => {
            format!(
                "reword the description of the {what} {} of {}",
                label(a),
                where_(&a.owner)
            )
        }
        (Kind::Changed, Some(b), Some(a)) => {
            let (x, y) = differing(&b.text, &a.text);
            let of = if e.kind == ElementKind::Model || a.owner.is_empty() || a.owner == a.id {
                String::new()
            } else {
                format!(" of {}", a.owner)
            };
            match (x.is_empty(), y.is_empty()) {
                (true, false) => format!("change the {what} {}{of}: add \"{y}\"", label(a)),
                (false, true) => format!("change the {what} {}{of}: remove \"{x}\"", label(b)),
                _ => format!(
                    "change the {what} {}{of}: \"{x}\" becomes \"{y}\"",
                    label(b)
                ),
            }
        }
        _ => format!("{} the {what}", kind.words()),
    }
}

/// The sentence of a change.
pub fn change(i: &Item) -> String {
    // Only a renamed element is told as it was written; the others with the
    // renames beside them followed.
    let before = match i.kind {
        Kind::Renamed => i.before.as_ref(),
        _ => i.base.as_ref(),
    };
    let mut s = sentence(i.kind, before, i.after.as_ref());
    if i.kind == Kind::Renamed && !i.follows.is_empty() {
        let n = i.follows.len();
        s += &format!(
            " ({n} {} that mention{} it follow{})",
            if n == 1 { "element" } else { "elements" },
            if n == 1 { "s" } else { "" },
            if n == 1 { "s" } else { "" },
        );
    }
    s
}
