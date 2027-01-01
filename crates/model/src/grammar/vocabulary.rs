//! Patch rules with the names of one model: what a patch may remove, and the
//! heads of what it may replace.

use super::*;
use crate::tuml::names::{Way, move_words, trigger_words};

/// Removal and replacement targets restricted to the elements of `m`.
pub(super) fn vocabulary_rules(m: &Model) -> Vec<(&'static str, G)> {
    let mut top: Vec<String> = m.enums.iter().map(|e| e.name.clone()).collect();
    top.extend(m.classes.iter().map(|c| c.name.clone()));
    let kinds = m.formats.iter().filter(|f| !f.shipped);
    top.extend(kinds.map(|f| f.name.clone()));
    top.extend(m.associations.iter().map(|a| a.name.clone()));
    top.extend(m.instances.iter().map(|i| i.name.clone()));
    let removable = alt(top.iter().map(|n| lit(n)).collect());

    let mut removals = Vec::new();
    for e in &m.enums {
        let items = e.literals.iter().map(|l| lit(&l.name)).collect();
        removals.push(seq(vec![
            lit(article_for(&e.name)),
            lit(&e.name),
            lit(":"),
            plus(seq(vec![lit("-"), alt(items)])),
        ]));
    }
    for c in &m.classes {
        let mut items: Vec<G> = c
            .attrs
            .iter()
            .map(|a| seq(words(&a.name).split(' ').map(lit).collect()))
            .collect();
        items.extend(
            c.invariants
                .iter()
                .map(|i| seq(vec![lit("Rule"), lit(&quoted(&i.name))])),
        );
        items.extend(c.derived.iter().map(|d| {
            let mut g = vec![lit("the")];
            g.extend(words(&d.name).split(' ').map(lit));
            seq(g)
        }));
        if let Some(sm) = &c.statemachine {
            items.push(seq(vec![phrase("State machine"), lit(&sm.name)]));
            let mut sm_items: Vec<G> = sm
                .states
                .iter()
                .map(|s| seq(vec![lit("state"), lit(&s.name)]))
                .collect();
            for t in &sm.transitions {
                let mut g = Vec::new();
                let way = Way::of(t);
                let trigger = trigger_words(&t.event.name, way);
                g.extend(trigger.split(' ').map(lit));
                g.push(lit(","));
                let (source, target) = (last_segment(&t.source), last_segment(&t.target));
                g.extend(move_words(source, target, way).split(' ').map(lit));
                sm_items.push(seq(g));
            }
            for s in &sm.states {
                let does = [("entering", &s.entry), ("leaving", &s.exit)];
                for (when, _) in does.iter().filter(|d| d.1.is_some()) {
                    sm_items.push(seq(vec![lit(when), lit(&s.name)]));
                }
            }
            removals.push(seq(vec![
                phrase("state machine"),
                lit(&sm.name),
                lit("for"),
                lit(article_for(&c.name)),
                lit(&c.name),
                lit(":"),
                plus(seq(vec![lit("-"), alt(sm_items)])),
            ]));
        }
        if !items.is_empty() {
            removals.push(seq(vec![
                lit(article_for(&c.name)),
                lit(&c.name),
                lit(":"),
                plus(seq(vec![lit("-"), alt(items)])),
            ]));
        }
    }
    // Preferences, for a class of the model or of a model it uses.
    let mut preferred: Vec<&str> = m
        .preferences
        .iter()
        .map(|p| last_segment(&p.class))
        .collect();
    preferred.sort_unstable();
    preferred.dedup();
    for class in preferred {
        let names = m
            .preferences
            .iter()
            .filter(|p| last_segment(&p.class) == class)
            .map(|p| seq(vec![lit("Preference"), lit(&quoted(&p.name))]))
            .collect();
        removals.push(seq(vec![
            lit(article_for(class)),
            lit(class),
            lit(":"),
            plus(seq(vec![lit("-"), alt(names)])),
        ]));
    }

    // Values of an instance, removed by name.
    for i in &m.instances {
        removals.push(seq(vec![
            lit(&i.name),
            lit(":"),
            plus(seq(vec![lit("-"), r("name")])),
        ]));
    }

    // Replacements: the head of each replaced element names an existing one.
    let mut heads = Vec::new();
    for e in &m.enums {
        heads.push(seq(vec![
            r("article"),
            lit(&e.name),
            phrase("is one of :"),
            r("literals"),
        ]));
    }
    if m.text_maximum.is_some() {
        heads.push(r("text_maximum"));
    }
    for f in m.formats.iter().filter(|f| !f.shipped) {
        heads.push(seq(vec![r("article"), lit(&f.name), r("format_body")]));
    }
    for c in &m.classes {
        heads.push(seq(vec![r("article"), lit(&c.name), r("class_body")]));
        for dv in &c.derived {
            let mut g = vec![lit("The")];
            g.extend(words(&dv.name).split(' ').map(lit));
            g.extend([
                lit("of"),
                lit(article_for(&c.name)),
                lit(&c.name),
                lit("is"),
                r("value"),
                lit("."),
                d(),
            ]);
            heads.push(seq(g));
        }
        for i in &c.invariants {
            heads.push(seq(vec![
                lit("Rule"),
                lit(&quoted(&i.name)),
                lit("for"),
                lit(article_for(&c.name)),
                lit(&c.name),
                opt(seq(vec![
                    lit("with"),
                    r("parameter"),
                    star(seq(vec![lit("and"), r("parameter")])),
                ])),
                lit(":"),
                r("condition"),
                lit("."),
                d(),
            ]));
        }
        if let Some(sm) = &c.statemachine {
            heads.push(seq(vec![
                phrase("State machine"),
                lit(&sm.name),
                lit("for"),
                lit(article_for(&c.name)),
                lit(&c.name),
                lit(":"),
                d(),
                r("states"),
                opt(r("machine_lines")),
            ]));
        }
    }
    for p in &m.preferences {
        let class = last_segment(&p.class);
        heads.push(seq(vec![
            lit("Preference"),
            lit(&quoted(&p.name)),
            lit("for"),
            lit(article_for(class)),
            lit(class),
            lit(":"),
            r("condition"),
            lit("."),
            r("preference_items"),
            d(),
        ]));
    }
    for a in &m.associations {
        heads.push(seq(vec![
            lit("Association"),
            lit(&a.name),
            lit(":"),
            d(),
            r("end"),
            plus(r("end")),
        ]));
    }
    let op_name = |name: &str| seq(words(name).split(' ').map(lit).collect());
    let mut operations: Vec<G> = Vec::new();
    for o in &m.operations {
        operations.push(op_name(&o.name));
        heads.push(seq(vec![
            lit("Operation"),
            op_name(&o.name),
            opt(seq(vec![
                lit("with"),
                r("bridge_parameter"),
                star(seq(vec![lit("and"), r("bridge_parameter")])),
            ])),
            lit("gives"),
            r("bridge_type"),
            opt(phrase("or refuses")),
            r("bridge_end"),
        ]));
    }
    let mut queries: Vec<G> = Vec::new();
    for q in &m.queries {
        queries.push(op_name(&q.name));
        heads.push(seq(vec![
            lit("Query"),
            op_name(&q.name),
            opt(seq(vec![lit("for"), r("small_article"), r("UPPER")])),
            opt(seq(vec![
                lit("with"),
                r("parameter"),
                star(seq(vec![lit("and"), r("parameter")])),
            ])),
            lit(":"),
            r("selection"),
            lit("."),
            d(),
        ]));
    }
    let mut requirements: Vec<G> = Vec::new();
    for q in &m.requirements {
        let name = lit(&format!("\"{}\"", q.name));
        requirements.push(name.clone());
        heads.push(seq(vec![
            lit("Requirement"),
            name,
            opt(seq(vec![lit("for"), r("small_article"), r("UPPER")])),
            r("requirement_rest"),
        ]));
    }
    let mut scenarios: Vec<G> = Vec::new();
    for s in &m.scenarios {
        let name = lit(&format!("\"{}\"", crate::tuml::names::words(&s.name)));
        scenarios.push(name.clone());
        heads.push(seq(vec![
            lit("Scenario"),
            name,
            lit("for"),
            r("small_article"),
            lit(crate::tuml::names::last_segment(&s.class)),
            r("scenario_rest"),
        ]));
    }
    let mut examples: Vec<G> = Vec::new();
    for x in &m.examples {
        let of = match (&x.operation, &x.format) {
            (_, Some(kind)) => format!("{} {kind}", crate::naming::article(kind, false)),
            (Some(op), _) => crate::tuml::names::words(op),
            _ => continue,
        };
        examples.push(phrase(&of));
        heads.push(seq(vec![
            phrase("Examples of"),
            phrase(&of),
            r("examples_rest"),
        ]));
    }
    if !m.instances.is_empty() {
        heads.push(r("instance"));
    }
    let mut rules = vec![
        ("replacement", alt(heads)),
        ("removable", removable),
        ("removal", alt(removals)),
    ];
    if !operations.is_empty() {
        rules.push(("removable_operation", alt(operations)));
    }
    if !queries.is_empty() {
        rules.push(("removable_query", alt(queries)));
    }
    if !requirements.is_empty() {
        rules.push(("removable_requirement", alt(requirements)));
    }
    if !scenarios.is_empty() {
        rules.push(("removable_scenario", alt(scenarios)));
    }
    if !examples.is_empty() {
        rules.push(("removable_examples", alt(examples)));
    }
    rules
}
