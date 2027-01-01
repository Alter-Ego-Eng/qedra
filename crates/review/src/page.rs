//! Markdown pages: the documentation of a model, and the review of a change.
//! Diagrams are Mermaid blocks, which GitHub, GitLab and most Markdown tools
//! render; `mmdc` turns them into SVG or PDF.

use std::collections::BTreeMap;

use qed_model::ir::{Class, Model, Sensitivity, Transition};
use qed_model::tuml::{self, Element, ElementKind, PrintError, names::words};

use crate::changes::{self, Comparison, Kind, badge, compare};
use crate::diff::{Change, ChangeKind, diff};
use crate::mermaid::{self, Mark, Marks};
use crate::nesting;
use crate::risk::Hazard;

/// A description as Markdown blocks: headings shifted down by `shift` levels
/// (at most 6) so they nest under the page's own headings, every line
/// prefixed with `indent`. Code blocks are left alone.
fn block(text: &str, shift: usize, indent: &str) -> String {
    let mut out = String::new();
    let mut fenced = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        let hashes = line.chars().take_while(|&c| c == '#').count();
        let line = if !fenced && (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            format!("{}{}", "#".repeat((hashes + shift).min(6)), &line[hashes..])
        } else {
            line.to_string()
        };
        if line.is_empty() {
            out.push('\n');
        } else {
            out.push_str(&format!("{indent}{line}\n"));
        }
    }
    out
}

/// Model text (names, types, conditions) as Markdown: punctuation that
/// Markdown would interpret is backslash-escaped, so a quoted string in a rule
/// such as `"<none>"` shows as written and never becomes HTML or emphasis.
pub fn md(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '|' | '~' | '&' | '!'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn description(out: &mut String, d: &Option<String>, shift: usize) {
    if let Some(d) = d {
        out.push_str(&block(d, shift, ""));
        out.push('\n');
    }
}

/// A list item: name, the rest of its line, and its description.
type Item = (String, String, Option<String>);

/// A list of items `- **name** rest`, each followed by its description,
/// indented. Model text in `name` and `rest` is escaped here.
fn list(out: &mut String, items: &[Item]) {
    let loose = items.iter().any(|(_, _, d)| d.is_some());
    let rendered: Vec<String> = items
        .iter()
        .map(|(name, rest, d)| {
            let mut s = format!("- **{}**{}\n", md(name), md(rest));
            if let Some(d) = d {
                s.push('\n');
                s.push_str(&block(d, 4, "  "));
            }
            s
        })
        .collect();
    out.push_str(&rendered.join(if loose { "\n" } else { "" }));
    out.push('\n');
}

fn mermaid_block(out: &mut String, diagram: &str) {
    out.push_str("```mermaid\n");
    out.push_str(diagram);
    out.push_str("```\n\n");
}

fn class_kind(c: &Class) -> String {
    match (&c.superclass, c.r#abstract) {
        (None, false) => "Class.".into(),
        (None, true) => "Abstract class.".into(),
        (Some(s), false) => format!("Class, a kind of [{s}](#{}).", mermaid::anchor(s)),
        (Some(s), true) => format!("Abstract class, a kind of [{s}](#{}).", mermaid::anchor(s)),
    }
}

/// How the model marks a value.
fn mark(sensitivity: Option<&Sensitivity>) -> Option<&'static str> {
    sensitivity.map(|m| match m {
        Sensitivity::Personal => "personal data",
        Sensitivity::Secret => "secret",
    })
}

/// The kinds of text the model declares or names, each with what it says.
fn kinds(s: &mut String, model: &Model) -> Result<(), PrintError> {
    let most = tuml::text_maximum(model)?;
    if model.formats.is_empty() && most.is_none() {
        return Ok(());
    }
    s.push_str("## Kinds of text\n\n");
    if let Some(most) = most {
        s.push_str(&format!("{most}\n\n"));
    }
    if model.formats.is_empty() {
        return Ok(());
    }
    let mut items: Vec<Item> = Vec::new();
    for f in &model.formats {
        let text = tuml::format_text(f)?;
        let says = text.split_once(" is ").map_or(text.as_str(), |t| t.1);
        let known = if f.shipped { " (known to qed)" } else { "" };
        let others = match f.synonyms.as_slice() {
            [] => String::new(),
            names => format!(", also called {}", names.join(" or ")),
        };
        items.push((
            f.name.clone(),
            format!("{others}{known}: {says}"),
            f.description.clone(),
        ));
    }
    list(s, &items);
    Ok(())
}

/// Every marked value, and the queries that give it: what someone who
/// answers for personal data asks of a system.
fn sensitive(s: &mut String, model: &Model) {
    let mut items: Vec<Item> = Vec::new();
    for c in &model.classes {
        for a in &c.attrs {
            let Some(mark) = mark(a.sensitivity.as_ref()) else {
                continue;
            };
            let gives: Vec<String> = model
                .queries
                .iter()
                .filter(|q| match &q.projection {
                    Some(p) => p == &a.id,
                    None => {
                        q.selects.as_ref() == Some(&c.id)
                            && a.sensitivity != Some(Sensitivity::Secret)
                    }
                })
                .map(|q| words(&q.name))
                .collect();
            let given = match gives.as_slice() {
                [] => String::new(),
                [one] => format!(", given by the query {one}"),
                more => format!(", given by the queries {}", more.join(", ")),
            };
            items.push((
                format!("{} of {}", words(&a.name), c.name),
                format!(": {mark}{given}"),
                None,
            ));
        }
    }
    for (element, p) in qed_model::kinds::sited_parameters(model) {
        let Some(mark) = mark(p.sensitivity.as_ref()) else {
            continue;
        };
        let site = tuml::names::last_segment(element);
        let name = format!("{} given to {}", words(&p.name), words(site));
        // An event names its parameters on each of its transitions.
        if !items.iter().any(|i| i.0 == name) {
            items.push((name, format!(": {mark}"), None));
        }
    }
    if !items.is_empty() {
        s.push_str("## Personal data and secrets\n\n");
        list(s, &items);
    }
}

/// The documentation page of a model: its description, class diagram, and
/// one section per enumeration, class and association, with every
/// description in full.
pub fn document(model: &Model) -> Result<String, PrintError> {
    let mut s = format!(
        "<!-- @generated by `qed render`. Do not edit. -->\n\n# {}\n\n*Model {}, version {}.*\n\n",
        model.name, model.name, model.version
    );
    description(&mut s, &model.description, 1);
    // A catalogue of kinds has nothing to draw.
    if model.formats.is_empty() || !model.classes.is_empty() {
        s.push_str("## Diagram\n\n");
        mermaid_block(&mut s, &mermaid::class_diagram(model, &Marks::new())?);
    }
    for e in &model.enums {
        s.push_str(&format!("## {}\n\n*Enumeration.*\n\n", e.name));
        description(&mut s, &e.description, 2);
        let items: Vec<Item> = e
            .literals
            .iter()
            .map(|l| (l.name.clone(), String::new(), l.description.clone()))
            .collect();
        list(&mut s, &items);
    }
    for c in &model.classes {
        s.push_str(&format!("## {}\n\n*{}*\n\n", c.name, class_kind(c)));
        description(&mut s, &c.description, 2);
        if !c.attrs.is_empty() {
            s.push_str("Attributes:\n\n");
            let mut items: Vec<Item> = Vec::new();
            for a in &c.attrs {
                let mark = mark(a.sensitivity.as_ref()).map_or(String::new(), |m| format!(", {m}"));
                let rest = format!(": {}{mark}", tuml::attribute_type(a)?);
                items.push((words(&a.name), rest, a.description.clone()));
            }
            list(&mut s, &items);
        }
        if !c.invariants.is_empty() {
            s.push_str("Rules:\n\n");
            let mut items: Vec<Item> = Vec::new();
            for inv in &c.invariants {
                let rest = format!(": {}.", tuml::rule_condition(inv)?);
                items.push((words(&inv.name), rest, inv.description.clone()));
            }
            list(&mut s, &items);
        }
        if let Some(sm) = &c.statemachine {
            s.push_str(&format!("### State machine {}\n\n", sm.name));
            description(&mut s, &sm.description, 3);
            mermaid_block(&mut s, &mermaid::state_diagram(c, sm, &Marks::new())?);
            let described: Vec<Item> = sm
                .states
                .iter()
                .filter(|st| st.description.is_some())
                .map(|st| (st.name.clone(), String::new(), st.description.clone()))
                .collect();
            if !described.is_empty() {
                s.push_str("States:\n\n");
                list(&mut s, &described);
            }
            let mut does: Vec<Item> = Vec::new();
            for st in &sm.states {
                for (words, action) in [("Entering", &st.entry), ("Leaving", &st.exit)] {
                    if let Some(a) = action {
                        let head = format!("{words} {}", st.name);
                        let text = format!(": {}.", tuml::action_text(&st.id, a)?);
                        does.push((head, text, a.description.clone()));
                    }
                }
            }
            if !does.is_empty() {
                s.push_str("Entering and leaving states:\n\n");
                list(&mut s, &does);
            }
            s.push_str("Transitions:\n\n");
            let mut items: Vec<Item> = Vec::new();
            for t in &sm.transitions {
                items.push((
                    element_text(model, &t.id)?,
                    String::new(),
                    t.description.clone(),
                ));
            }
            list(&mut s, &items);
        }
    }
    for a in &model.associations {
        s.push_str(&format!("## {}\n\n*Association.*\n\n", a.name));
        description(&mut s, &a.description, 2);
        let mut items: Vec<Item> = Vec::new();
        for e in &a.ends {
            let line = tuml::end_line(e)?;
            let rest = format!(": {}", line.split_once(": ").map_or("", |x| x.1));
            items.push((words(&e.name), rest, e.description.clone()));
        }
        list(&mut s, &items);
    }
    kinds(&mut s, model)?;
    sensitive(&mut s, model);
    requirements(&mut s, model)?;
    if !model.queries.is_empty() {
        s.push_str("## Queries\n\n");
        let mut items: Vec<Item> = Vec::new();
        for q in &model.queries {
            // `Query NAME[ for a C][ with …]:` then the selection.
            let text = tuml::query_text(q)?;
            let (head, body) = text.split_once(":\n").unwrap_or((&text, ""));
            let head = head.strip_prefix("Query ").unwrap_or(head);
            let body = body.split_whitespace().collect::<Vec<_>>().join(" ");
            items.push((head.to_string(), format!(": {body}"), q.description.clone()));
        }
        list(&mut s, &items);
    }
    while s.ends_with("\n\n") {
        s.pop();
    }
    Ok(s)
}

/// The requirements of a model: each with its words, what it refines and
/// the elements that meet it, then a traceability table.
fn requirements(s: &mut String, model: &Model) -> Result<(), PrintError> {
    if model.requirements.is_empty() {
        return Ok(());
    }
    s.push_str("## Requirements\n\n");
    for r in &model.requirements {
        s.push_str(&format!("### {}\n\n", md(&r.name)));
        let mut facts: Vec<String> = Vec::new();
        if let Some(c) = &r.context {
            facts.push(format!("For [{c}](#{}).", mermaid::anchor(c)));
        }
        if !r.refines.is_empty() {
            let names: Vec<String> = r.refines.iter().map(|p| md(&label(p))).collect();
            facts.push(format!("Refines {}.", names.join(", ")));
        }
        let details: Vec<String> = model
            .requirements
            .iter()
            .filter(|c| c.refines.contains(&r.id))
            .map(|c| md(&c.name))
            .collect();
        if !details.is_empty() {
            facts.push(format!("Detailed by {}.", details.join(", ")));
        }
        if !facts.is_empty() {
            s.push_str(&format!("*{}*\n\n", facts.join(" ")));
        }
        description(s, &r.description, 3);
        if r.satisfied_by.is_empty() {
            if details.is_empty() {
                s.push_str("⚠️ No element of the model meets it yet.\n\n");
            }
        } else {
            s.push_str("Met by:\n\n");
            for id in &r.satisfied_by {
                s.push_str(&format!("- {}\n", md(&tuml::trace_item(model, r, id)?)));
            }
            s.push('\n');
        }
    }
    s.push_str("### Traceability\n\n| Requirement | Refines | Met by |\n| --- | --- | --- |\n");
    for r in &model.requirements {
        let refines: Vec<String> = r.refines.iter().map(|p| md(&label(p))).collect();
        let met: Vec<String> = r
            .satisfied_by
            .iter()
            .map(|id| tuml::trace_item(model, r, id).map(|t| md(&t)))
            .collect::<Result<_, _>>()?;
        s.push_str(&format!(
            "| {} | {} | {} |\n",
            md(&r.name),
            if refines.is_empty() {
                "—".into()
            } else {
                refines.join("<br>")
            },
            if met.is_empty() {
                "—".into()
            } else {
                met.join("<br>")
            }
        ));
    }
    s.push('\n');
    Ok(())
}

/// A requirement's name from its identifier.
fn label(id: &str) -> String {
    id.strip_prefix("requirement.").unwrap_or(id).to_string()
}

/// Whether a change to element `changed` (of top-level owner `owner`)
/// touches `traced`, an element a requirement names: the element itself, or
/// a part of it (an attribute of a traced class, a transition of a traced
/// state machine).
fn touches(traced: &str, changed: &str, owner: &str) -> bool {
    changed == traced
        || owner == traced
        || changed.starts_with(&format!("{traced}."))
        || changed.starts_with(&format!("{traced}["))
}

/// The requirements a change from one model to another concerns, each with what
/// changes and meets it.
pub fn concerned(old: &Model, new: &Model) -> Result<Vec<(String, Vec<String>)>, PrintError> {
    Ok(affected(old, new, &diff(old, new)?))
}

/// The requirements a change affects, each with the changed elements that
/// meet it: requirements met by a changed element, and changed requirements.
fn affected(old: &Model, new: &Model, changes: &[Change]) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for r in new.requirements.iter().chain(&old.requirements) {
        if out.iter().any(|(n, _)| *n == r.name) {
            continue;
        }
        let mut why: Vec<String> = Vec::new();
        for c in changes {
            let e = c.element();
            if e.kind == ElementKind::Requirement {
                if e.id == r.id {
                    why.push("the requirement itself".into());
                }
                continue;
            }
            // The element itself when the requirement names it, otherwise
            // the closest element named that contains it.
            let direct = r.satisfied_by.iter().find(|t| **t == e.id);
            let mut whole: Vec<&String> = r
                .satisfied_by
                .iter()
                .filter(|t| {
                    touches(t, &e.id, &e.owner)
                        || [old, new].iter().any(|m| nesting::reaches(m, &e.id, t))
                })
                .collect();
            whole.sort_by_key(|t| std::cmp::Reverse(t.len()));
            if let Some(t) = direct.or(whole.first().copied()) {
                let named = tuml::trace_item(new, r, t)
                    .or_else(|_| tuml::trace_item(old, r, t))
                    .unwrap_or_else(|_| t.clone());
                let what = if e.id == *t {
                    named
                } else {
                    format!("{named} (its {} {})", e.kind.words(), first_line(&e.text))
                };
                if !why.contains(&what) {
                    why.push(what);
                }
            }
        }
        if !why.is_empty() {
            out.push((r.name.clone(), why));
        }
    }
    out
}

fn first_line(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or("")
        .trim_end_matches(':')
        .to_string()
}

fn element_text(model: &Model, id: &str) -> Result<String, PrintError> {
    Ok(tuml::elements(model)?
        .into_iter()
        .find(|e| e.id == id)
        .map(|e| e.text)
        .unwrap_or_default())
}

// ---- review ---------------------------------------------------------------

/// Where an element's line goes in a review diff, within its owner.
fn section(kind: ElementKind) -> u8 {
    match kind {
        ElementKind::Model
        | ElementKind::Enum
        | ElementKind::TextFormat
        | ElementKind::Class
        | ElementKind::Association
        | ElementKind::Operation
        | ElementKind::Query
        | ElementKind::Requirement
        | ElementKind::Scenario
        | ElementKind::Examples
        | ElementKind::Code
        | ElementKind::Instance
        | ElementKind::Actor => 0,
        ElementKind::Literal | ElementKind::Attribute | ElementKind::End | ElementKind::Slot => 1,
        ElementKind::Derived | ElementKind::Rule | ElementKind::Preference | ElementKind::Right => {
            2
        }
        ElementKind::StateMachine => 3,
        ElementKind::State => 4,
        ElementKind::Action => 5,
        ElementKind::Transition => 6,
    }
}

/// An element as review lines, each starting with `sign`.
fn diff_lines(out: &mut String, sign: char, e: &Element) {
    let (indent, text) = match e.kind {
        ElementKind::Literal | ElementKind::Attribute | ElementKind::End => {
            ("  ", format!("- {}", e.text))
        }
        ElementKind::State => ("  ", format!("- state {}", e.text)),
        ElementKind::Action | ElementKind::Transition => ("  ", format!("- {}", e.text)),
        _ => ("", e.text.clone()),
    };
    out.push_str(&format!("{sign} {indent}{text}\n"));
    if let Some(d) = &e.description {
        for line in d.lines() {
            out.push_str(&format!("{sign} {indent}  > {line}\n").replace("> \n", ">\n"));
        }
    }
}

fn find_transition<'m>(model: &'m Model, id: &str) -> Option<&'m Transition> {
    model
        .classes
        .iter()
        .filter_map(|c| c.statemachine.as_ref())
        .flat_map(|sm| &sm.transitions)
        .find(|t| t.id == id)
}

/// The class-diagram node names of a model.
fn nodes(model: &Model) -> Vec<&str> {
    let mut out: Vec<&str> = model.enums.iter().map(|e| e.name.as_str()).collect();
    out.extend(model.classes.iter().map(|c| c.name.as_str()));
    out.extend(
        model
            .associations
            .iter()
            .filter(|a| a.ends.len() != 2)
            .map(|a| a.name.as_str()),
    );
    out
}

/// The icon of a kind of change, for Markdown.
fn icon(k: Kind) -> &'static str {
    match k {
        Kind::Added => "🟩",
        Kind::Changed => "🟨",
        Kind::Renamed | Kind::Moved => "🟦",
        Kind::Removed => "🟥",
    }
}

/// The state whose action has this identifier (`Pump.Therapy[entering
/// Running]`).
fn of_action(sm: &qed_model::ir::StateMachine, id: &str) -> Option<String> {
    let name = id.strip_suffix(']')?.rsplit(' ').next()?;
    let state = sm.states.iter().find(|s| s.name == name)?;
    Some(state.id.clone())
}

/// The merged state machine of a class: the new machine with the states and
/// transitions the change removed, its state marks and transition marks.
fn merged_machine(
    items: &[changes::Item],
    before: Option<&Class>,
    after: Option<&Class>,
) -> Option<(Class, qed_model::ir::StateMachine, Marks, Marks)> {
    let (b, a) = (before?, after?);
    let (old_sm, new_sm) = (b.statemachine.as_ref()?, a.statemachine.as_ref()?);
    let mut sm = new_sm.clone();
    let (mut states, mut edges) = (Marks::new(), Marks::new());
    for i in items {
        let e = i.element();
        if e.owner != a.name {
            continue;
        }
        let mark = match i.kind {
            Kind::Added => Mark::Added,
            Kind::Changed => Mark::Changed,
            Kind::Renamed | Kind::Moved => Mark::Renamed,
            Kind::Removed => Mark::Removed,
        };
        match e.kind {
            ElementKind::State => {
                if i.kind == Kind::Removed
                    && let Some(st) = old_sm.states.iter().find(|s| s.id == e.id)
                {
                    sm.states.push(st.clone());
                }
                states.insert(e.id.clone(), mark);
            }
            ElementKind::Transition => {
                if i.kind == Kind::Removed
                    && let Some(t) = old_sm.transitions.iter().find(|t| t.id == e.id)
                {
                    sm.transitions.push(t.clone());
                }
                edges.insert(e.id.clone(), mark);
            }
            ElementKind::Action => {
                if let Some(st) = of_action(&sm, &e.id) {
                    states.entry(st).or_insert(Mark::Changed);
                }
            }
            _ => {}
        }
    }
    Some((a.clone(), sm, states, edges))
}

/// The new model with the enumerations, classes and associations the change
/// removed: what one merged diagram shows. One that is renamed is there
/// already.
fn union(old: &Model, new: &Model, items: &[changes::Item]) -> Model {
    let mut m = new.clone();
    let there = |id: &str| {
        let was = |i: &&changes::Item| i.before.as_ref().is_some_and(|b| b.id == id);
        items.iter().filter(was).any(|i| i.kind == Kind::Renamed)
    };
    for e in &old.enums {
        if !there(&e.id) && !m.enums.iter().any(|x| x.name == e.name) {
            m.enums.push(e.clone());
        }
    }
    for c in &old.classes {
        if !there(&c.id) && !m.classes.iter().any(|x| x.name == c.name) {
            m.classes.push(c.clone());
        }
    }
    for a in &old.associations {
        if !there(&a.id) && !m.associations.iter().any(|x| x.name == a.name) {
            m.associations.push(a.clone());
        }
    }
    m
}

/// Marks of the merged diagram: a whole element added or removed, else
/// changed, else only renamed or moved members.
fn merged_marks(items: &[changes::Item], model: &Model) -> Marks {
    let nodes = nodes(model);
    let rank = |m: Mark| match m {
        Mark::Added | Mark::Removed => 3,
        Mark::Changed => 2,
        Mark::Renamed => 1,
    };
    let mut marks = Marks::new();
    for i in items {
        let mut put = |owner: &str, mark: Mark| {
            if owner.is_empty() || !nodes.contains(&owner) {
                return;
            }
            let e = marks.entry(owner.to_string()).or_insert(mark);
            if rank(mark) > rank(*e) {
                *e = mark;
            }
        };
        let e = i.element();
        let whole = section(e.kind) == 0 && e.owner == tuml::names::last_segment(&e.id);
        let mark = match (i.kind, whole) {
            (Kind::Added, true) => Mark::Added,
            (Kind::Removed, true) => Mark::Removed,
            (Kind::Renamed | Kind::Moved, _) => Mark::Renamed,
            _ => Mark::Changed,
        };
        put(&e.owner, mark);
        if let Some(b) = &i.before {
            put(&b.owner, mark);
        }
    }
    marks
}

fn class_marks(changes: &[Change], model: &Model, after: bool) -> Marks {
    let nodes = nodes(model);
    let mut marks = Marks::new();
    for c in changes {
        let e = c.element();
        if e.owner.is_empty() || !nodes.contains(&e.owner.as_str()) {
            continue;
        }
        let whole = section(e.kind) == 0;
        let mark = match (c.kind, whole, after) {
            (ChangeKind::Added, true, true) => Mark::Added,
            (ChangeKind::Removed, true, false) => Mark::Removed,
            (ChangeKind::Added, true, false) | (ChangeKind::Removed, true, true) => continue,
            _ => Mark::Changed,
        };
        let entry = marks.entry(e.owner.clone()).or_insert(mark);
        if mark != Mark::Changed {
            *entry = mark;
        }
    }
    marks
}

fn state_marks(changes: &[Change], model: &Model, class: &str, after: bool) -> Marks {
    let mut marks = Marks::new();
    for c in changes {
        let e = c.element();
        if e.owner != class {
            continue;
        }
        match (e.kind, c.kind, after) {
            (ElementKind::State, ChangeKind::Added, true) => {
                marks.insert(e.id.clone(), Mark::Added);
            }
            (ElementKind::State, ChangeKind::Removed, false) => {
                marks.insert(e.id.clone(), Mark::Removed);
            }
            (ElementKind::State, ChangeKind::Changed, _) => {
                marks.entry(e.id.clone()).or_insert(Mark::Changed);
            }
            (ElementKind::Transition, kind, _) => {
                let present = match kind {
                    ChangeKind::Added => after,
                    ChangeKind::Removed => !after,
                    ChangeKind::Changed => true,
                };
                if present && let Some(t) = find_transition(model, &e.id) {
                    marks.entry(t.source.clone()).or_insert(Mark::Changed);
                }
            }
            (ElementKind::Action, ..) => {
                let machines = model.classes.iter().filter_map(|c| c.statemachine.as_ref());
                if let Some(st) = machines
                    .filter(|sm| e.id.starts_with(&format!("{}[", sm.id)))
                    .find_map(|sm| of_action(sm, &e.id))
                {
                    marks.entry(st).or_insert(Mark::Changed);
                }
            }
            _ => {}
        }
    }
    marks
}

/// The review page of a change from `old` to `new`: every changed element as
/// a diff in the words of the language, then the class diagram and each
/// affected state machine before and after, with changes highlighted.
pub fn review(old: &Model, new: &Model) -> Result<String, PrintError> {
    let c = compare(old, new)?;
    review_of(&c, &crate::risk::hazards(&c))
}

/// [`review`] of states compared already, with their hazards.
pub fn review_of(c: &Comparison<'_>, hazards: &[Hazard]) -> Result<String, PrintError> {
    let (old, new, items) = (c.old, c.new, &c.items);
    let changes = diff(old, new)?;
    let title = if old.version == new.version {
        format!("{}, version {}", new.name, new.version)
    } else {
        format!(
            "{}, version {} to version {}",
            new.name, old.version, new.version
        )
    };
    let mut s =
        format!("<!-- @generated by `qed diff`. Do not edit. -->\n\n# Review of {title}\n\n");
    if changes.is_empty() {
        s.push_str("No changes.\n");
        return Ok(s);
    }
    // In short: the badge and one sentence per change.
    s.push_str(&format!("**`{}`**\n\n", badge(items)));
    // Hazards first: what to check, named and counted, never a score.
    if !crate::risk::off() {
        s.push_str(&format!(
            "**Hazards:** {}\n\n",
            crate::risk::summary(hazards)
        ));
    }
    for h in hazards {
        s.push_str(&format!(
            "- {} **{}**: {}\n",
            h.category.icon(),
            h.category.words(),
            md(&h.sentence)
        ));
        if let Some((b, a)) = &h.ranges {
            let [x, y] = crate::risk::number_line(b, a, 40);
            s.push_str(&format!("\n  ```text\n  {x}\n  {y}\n  ```\n\n"));
        }
    }
    if !hazards.is_empty() {
        s.push('\n');
    }
    s.push_str(if crate::risk::off() {
        "**Changes:**\n\n"
    } else {
        "**Changes** (most significant first, related changes together)**:**\n\n"
    });
    for i in crate::risk::review_order(items, hazards)
        .into_iter()
        .map(|k| &items[k])
    {
        s.push_str(&format!("- {} {}\n", icon(i.kind), md(&i.sentence)));
    }
    let touched = affected(old, new, &changes);
    if !touched.is_empty() {
        s.push_str("\n**Requirements to check again:**\n\n");
        for (name, why) in &touched {
            s.push_str(&format!("- **{}**: {}\n", md(name), md(&why.join("; "))));
        }
    }
    s.push_str("\n## Changes\n\n");
    // Group by owner, in order of first appearance.
    let mut owners: Vec<&str> = Vec::new();
    for c in &changes {
        let o = c.element().owner.as_str();
        if !owners.contains(&o) {
            owners.push(o);
        }
    }
    let old_elements = tuml::elements(old)?;
    let new_elements = tuml::elements(new)?;
    let head = |id: &str| -> Option<&Element> {
        new_elements
            .iter()
            .chain(&old_elements)
            .find(|e| e.id == id)
    };
    for owner in owners {
        let mut group: Vec<&Change> = changes
            .iter()
            .filter(|c| c.element().owner == owner)
            .collect();
        group.sort_by_key(|c| section(c.element().kind));
        s.push_str(&format!(
            "### {}\n\n```diff\n",
            if owner.is_empty() { "Model" } else { owner }
        ));
        let changed_ids: BTreeMap<&str, ()> = group
            .iter()
            .map(|c| (c.element().id.as_str(), ()))
            .collect();
        let mut context_shown = false;
        let mut machine_shown = false;
        for c in &group {
            let e = c.element();
            let sec = section(e.kind);
            if sec == 1 && !context_shown && !changed_ids.contains_key(owner) {
                if let Some(h) = head(owner) {
                    s.push_str(&format!("  {}\n", h.text));
                }
                context_shown = true;
            }
            if sec >= 4 && !machine_shown {
                let sm = new_elements
                    .iter()
                    .chain(&old_elements)
                    .find(|x| x.owner == owner && x.kind == ElementKind::StateMachine);
                if let Some(sm) = sm
                    && !changed_ids.contains_key(sm.id.as_str())
                {
                    s.push_str(&format!("  {}\n", sm.text));
                }
                machine_shown = true;
            }
            if let Some(b) = &c.before {
                diff_lines(&mut s, '-', b);
            }
            if let Some(a) = &c.after {
                diff_lines(&mut s, '+', a);
            }
        }
        s.push_str("```\n\n");
    }
    s.push_str(
        "## Class diagram\n\nThe model after the change, with what was removed: \
         🟩 added, 🟨 changed, 🟦 renamed or moved members, 🟥 (dashed) removed.\n\n",
    );
    let merged = union(old, new, items);
    mermaid_block(
        &mut s,
        &mermaid::class_diagram(&merged, &merged_marks(items, &merged))?,
    );
    s.push_str("<details><summary>Before and after</summary>\n\n### Before\n\n");
    mermaid_block(
        &mut s,
        &mermaid::class_diagram(old, &class_marks(&changes, old, false))?,
    );
    s.push_str("### After\n\n");
    mermaid_block(
        &mut s,
        &mermaid::class_diagram(new, &class_marks(&changes, new, true))?,
    );
    s.push_str("</details>\n\n");
    // State machines touched by the change.
    let touched: Vec<&str> = {
        let mut v: Vec<&str> = Vec::new();
        for c in &changes {
            let e = c.element();
            if matches!(
                e.kind,
                ElementKind::StateMachine
                    | ElementKind::State
                    | ElementKind::Action
                    | ElementKind::Transition
            ) && !v.contains(&e.owner.as_str())
            {
                v.push(e.owner.as_str());
            }
        }
        v
    };
    for owner in touched {
        let find = |m: &'_ Model| m.classes.iter().find(|c| c.name == owner).cloned();
        let (before, after) = (find(old), find(new));
        let name = after
            .as_ref()
            .or(before.as_ref())
            .and_then(|c| c.statemachine.as_ref())
            .map(|sm| sm.name.clone())
            .unwrap_or_default();
        s.push_str(&format!("## State machine {name} of {owner}\n\n"));
        if let Some((c, sm, states, edges)) = merged_machine(items, before.as_ref(), after.as_ref())
        {
            s.push_str(
                "The machine after the change, with what was removed; transitions are \
                 marked `+` added, `~` changed, `−` removed.\n\n",
            );
            mermaid_block(
                &mut s,
                &mermaid::state_diagram_with(&c, &sm, &states, &edges)?,
            );
        }
        s.push_str("<details><summary>Before and after</summary>\n\n");
        for (label, class, model, is_after) in [
            ("Before", &before, old, false),
            ("After", &after, new, true),
        ] {
            s.push_str(&format!("### {label}\n\n"));
            match class
                .as_ref()
                .and_then(|c| c.statemachine.as_ref().map(|sm| (c, sm)))
            {
                Some((c, sm)) => mermaid_block(
                    &mut s,
                    &mermaid::state_diagram(c, sm, &state_marks(&changes, model, owner, is_after))?,
                ),
                None => s.push_str("No state machine.\n\n"),
            }
        }
        s.push_str("</details>\n\n");
    }
    while s.ends_with("\n\n") {
        s.pop();
    }
    Ok(s)
}
