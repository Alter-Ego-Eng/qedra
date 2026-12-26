//! The rules of the self metamodels, generated as Rust checks (step 35e),
//! back to back with the Lean gate: on every IR fixture, the generated Rust
//! rules fail exactly where the gate reports their catalogue entries (the
//! gate's diagnostics are the fixture's `.expected.json`, or none for a
//! fixture that passes it). A rule with a hand-written Rust oracle is also
//! compared with it (`tuml::inheritance`).

use std::collections::BTreeSet;
use std::path::Path;

use tuml::ir::Model;

/// Every failure of a generated rule, as the gate reports it (QED-SRS-5
/// states and transitions: the rules of `machines.tuml`, back to back with
/// the gate below): the
/// catalogue entry and the element.
fn failures(m: &Model) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    let mut fail = |rule: &str, element: &str| {
        out.insert((rule.to_string(), element.to_string()));
    };
    for e in &m.enums {
        if !e.the_name_of_an_enumeration_is_an_identifier() {
            fail("S.Identifier", &e.id);
        }
        for l in &e.literals {
            if !l.the_name_of_a_value_of_an_enumeration_is_an_identifier() {
                fail("S.Identifier", &l.id);
            }
        }
    }
    for c in &m.classes {
        if !c.the_name_of_a_class_is_an_identifier() {
            fail("S.Identifier", &c.id);
        }
        if !m.a_superclass_is_a_class(c) {
            fail("S.Superclass", &c.id);
        }
        let on_circle = !m.inheritance_has_no_circles(c);
        // Back to back with the parser's Rust oracle as well.
        assert_eq!(
            on_circle,
            tuml::inheritance::circle(m, &c.id).is_some(),
            "{}",
            c.id
        );
        if on_circle {
            fail("S.Inheritance", &c.id);
        }
        for a in &c.attrs {
            if !a.the_name_of_an_attribute_is_an_identifier() {
                fail("S.Identifier", &a.id);
            }
            // The gate reports a multiplicity only once the type resolves.
            if !tuml::ir::resolves(m, &a.r#type) {
                fail("S.TypeResolves", &a.id);
            } else if !a.multiplicity.a_multiplicity_is_a_range() {
                fail("S.Multiplicity", &a.id);
            }
        }
        for i in &c.invariants {
            if !i.the_name_of_a_rule_is_an_identifier() {
                fail("S.Identifier", &i.id);
            }
        }
        if let Some(sm) = &c.statemachine {
            if !sm.the_name_of_a_state_machine_is_an_identifier() {
                fail("S.Identifier", &sm.id);
            }
            let initial = sm.the_initial_state_is_a_state();
            if !initial {
                fail("SM.Initial", &sm.id);
            }
            for s in &sm.states {
                if !s.the_name_of_a_state_is_an_identifier() {
                    fail("S.Identifier", &s.id);
                }
                // Silent while the initial state is missing, as in the gate:
                // `SM.Initial` is the root cause.
                if initial && !sm.every_state_is_reachable(s) {
                    fail("SM.Reachable", &s.id);
                }
            }
            for t in &sm.transitions {
                if !sm.transition_ends_are_states(t) {
                    fail("SM.Endpoints", &t.id);
                }
                if !sm.no_exit_from_a_final_state(t) {
                    fail("SM.FinalNoExit", &t.id);
                }
            }
            // The gate names each competing transition; compared by machine.
            if !sm.transitions_are_deterministic() {
                fail("SM.Deterministic", &sm.id);
            }
        }
    }
    // Every other name that reaches generated code.
    if !m.the_name_of_a_model_is_an_identifier() {
        fail("S.Identifier", &m.name);
    }
    let mut params: Vec<(&str, &tuml::ir::Parameter)> = Vec::new();
    for c in &m.classes {
        for d in &c.derived {
            if !d.the_name_of_a_derived_value_is_an_identifier() {
                fail("S.Identifier", &d.id);
            }
        }
        for i in &c.invariants {
            params.extend(i.params.iter().map(|p| (i.id.as_str(), p)));
        }
        for t in c.statemachine.iter().flat_map(|sm| &sm.transitions) {
            if !t.event.the_name_of_an_event_is_an_identifier() {
                fail("S.Identifier", &t.id);
            }
            params.extend(t.event.params.iter().map(|p| (t.id.as_str(), p)));
        }
    }
    for o in &m.operations {
        if !o.the_name_of_an_operation_is_an_identifier() {
            fail("S.Identifier", &o.id);
        }
        params.extend(o.params.iter().chain([&o.result]).map(|p| (o.id.as_str(), p)));
    }
    for q in &m.queries {
        if !q.the_name_of_a_query_is_an_identifier() {
            fail("S.Identifier", &q.id);
        }
        params.extend(q.params.iter().map(|p| (q.id.as_str(), p)));
    }
    for (element, p) in params {
        if !p.the_name_of_a_parameter_is_an_identifier() {
            fail("S.Identifier", element);
        }
    }
    for a in &m.actors {
        if !a.the_name_of_an_actor_is_an_identifier() {
            fail("S.Identifier", &a.id);
        }
    }
    for i in &m.instances {
        if !i.the_name_of_an_instance_is_an_identifier() {
            fail("S.Identifier", &i.name);
        }
    }
    for a in &m.associations {
        if !a.the_name_of_an_association_is_an_identifier() {
            fail("S.Identifier", &a.id);
        }
        if !a.an_association_has_two_ends() {
            fail("S.AssociationEnds", &a.id);
        }
        for e in &a.ends {
            if !e.the_name_of_an_association_end_is_an_identifier() {
                fail("S.Identifier", &e.id);
            }
            if !m.association_ends_name_classes(a, e) || !e.multiplicity.a_multiplicity_is_a_range()
            {
                fail("S.AssociationEnd", &e.id);
            }
        }
    }
    out
}

/// The gate's diagnostics of the rules the generated checks cover.
fn reported(expected: &Path, covered: &BTreeSet<String>) -> BTreeSet<(String, String)> {
    let Ok(text) = std::fs::read_to_string(expected) else {
        return BTreeSet::new();
    };
    let ds: serde_json::Value = serde_json::from_str(&text).unwrap();
    ds.as_array()
        .unwrap()
        .iter()
        .filter(|d| d["severity"] == "Error")
        .map(|d| {
            let rule = d["rule"].as_str().unwrap().to_string();
            let mut element = d["element"].as_str().unwrap().to_string();
            if rule == "SM.Deterministic"
                && let Some((machine, _)) = element.split_once('[')
            {
                element = machine.to_string();
            }
            (rule, element)
        })
        .filter(|(rule, _)| covered.contains(rule))
        .collect()
}

#[test]
fn generated_rules_agree_with_the_gate_on_every_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../model/fixtures");
    let covered: BTreeSet<String> = [
        "S.Identifier",
        "S.Superclass",
        "S.Inheritance",
        "S.Multiplicity",
        "S.TypeResolves",
        "S.AssociationEnds",
        "S.AssociationEnd",
        "SM.Initial",
        "SM.Reachable",
        "SM.Endpoints",
        "SM.FinalNoExit",
        "SM.Deterministic",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let mut files: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .chain(std::fs::read_dir(root.join("gate")).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".ir.json"))
        .collect();
    files.sort();
    let (mut compared, mut failing) = (0, BTreeSet::new());
    let mut problems = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        let Ok(m) = serde_json::from_str::<Model>(&text) else {
            continue;
        };
        let name = f.to_string_lossy().replace(".ir.json", ".expected.json");
        let gate = reported(Path::new(&name), &covered);
        let rust = failures(&m);
        if gate != rust {
            problems.push(format!(
                "{}: gate {gate:?}, generated rules {rust:?}",
                f.display()
            ));
        }
        compared += 1;
        failing.extend(gate.into_iter().map(|(rule, _)| rule));
    }
    assert!(compared > 20, "only {compared} fixtures read");
    // Every rule is seen failing on some fixture, not only holding.
    assert_eq!(failing, covered, "rules never seen failing");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// `E.AssignTarget` is also of attributes the class does not have, so the
/// generated rule "an attribute is set once" is compared by itself.
#[test]
fn a_transition_that_sets_an_attribute_twice_is_refused() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../model/fixtures/gate");
    let covered = BTreeSet::from(["E.AssignTarget".to_string()]);
    let mut seen = 0;
    for name in ["broken-updates", "broken-shop"] {
        let text = std::fs::read_to_string(root.join(format!("{name}.ir.json"))).unwrap();
        let m: Model = serde_json::from_str(&text).unwrap();
        let gate = reported(&root.join(format!("{name}.expected.json")), &covered);
        for t in m
            .classes
            .iter()
            .filter_map(|c| c.statemachine.as_ref())
            .flat_map(|sm| &sm.transitions)
            .filter(|t| !t.an_attribute_is_set_once())
        {
            assert!(gate.iter().any(|(_, e)| *e == t.id), "{name}: {}", t.id);
            seen += 1;
        }
    }
    assert_eq!(seen, 2);
}

#[test]
fn the_parser_refuses_a_circle_of_kinds_where_it_is_written() {
    let text = "Model M, version 1.\n\nAn A is a kind of B and has:\n  - x: integer\n\nA B is a kind of A and has:\n  - y: integer\n\nA C is a kind of A and has:\n  - z: integer\n";
    let e = tuml::parse(text).unwrap_err().to_string();
    assert!(
        e.contains("line 3")
            && e.contains("A is a kind of itself: A is a kind of B is a kind of A"),
        "{e}"
    );
    assert!(!e.contains("C is a kind of itself"), "{e}");
}

/// Every expression in a JSON value, at any depth.
fn expressions(v: &serde_json::Value, out: &mut Vec<tuml::ir::Expr>) {
    match v {
        serde_json::Value::Object(o) => {
            if o.len() == 1
                && let Ok(e) = serde_json::from_value::<tuml::ir::Expr>(v.clone())
            {
                out.push(e);
            }
            for x in o.values() {
                expressions(x, out);
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| expressions(x, out)),
        _ => {}
    }
}

/// The walks of `model/self/expressions.tuml` (`uses`, `calls`, `reads`,
/// `binds`), generated (step 35e), back to back with the hand-written walks
/// they replaced, on every expression of every fixture, for every name each
/// reads and one it does not. Renaming, which now asks `binds` which parts
/// a binder hides, is compared with the hand-written renaming too.
#[test]
fn generated_walks_agree_with_the_hand_written_ones() {
    use tuml::ir::Expr;
    fn uses(e: &Expr, name: &str) -> bool {
        matches!(e, Expr::ParamRef { name: n } if n == name)
            || e.children().into_iter().any(|c| uses(c, name))
    }
    fn calls(e: &Expr, op: &str) -> bool {
        matches!(e, Expr::Invoke { operation, .. } if operation == op)
            || e.children().into_iter().any(|c| calls(c, op))
    }
    fn list_of(e: &Expr) -> Option<&str> {
        match e {
            Expr::Count { list }
            | Expr::Sum { list }
            | Expr::Extreme { list, .. }
            | Expr::Exists { list, .. }
            | Expr::ForAll { list, .. }
            | Expr::Accumulate { list, .. }
            | Expr::Distinct { list, .. } => Some(list),
            _ => None,
        }
    }
    fn reads(e: &Expr, list: &str) -> bool {
        list_of(e) == Some(list) || e.children().into_iter().any(|c| reads(c, list))
    }
    fn binds(e: &Expr, name: &str) -> bool {
        match e {
            Expr::Exists { var, .. }
            | Expr::ForAll { var, .. }
            | Expr::Accumulate { var, .. }
            | Expr::ElementsOf { var, .. }
            | Expr::Repeat { var, .. }
            | Expr::Parts { var, .. }
            | Expr::LinkedEach { var, .. }
            | Expr::LinkedSum { var, .. } => var == name,
            Expr::Distinct { var, other, .. } => var == name || other == name,
            Expr::Spell { var, index, .. } => var == name || index == name,
            _ => false,
        }
    }
    fn rename(e: &mut Expr, from: &str, to: &str) {
        match e {
            Expr::ParamRef { name } if name == from => *name = to.to_string(),
            Expr::Exists { var, .. }
            | Expr::ForAll { var, .. }
            | Expr::Accumulate { var, .. }
            | Expr::LinkedEach { var, .. }
            | Expr::LinkedSum { var, .. }
                if var == from => {}
            Expr::ElementsOf { var, object, .. } | Expr::Parts { var, object, .. }
                if var == from =>
            {
                rename(object, from, to)
            }
            Expr::Repeat { var, start, .. } if var == from => rename(start, from, to),
            Expr::Spell {
                var, index, text, ..
            } if var == from || index == from => rename(text, from, to),
            Expr::Distinct { var, other, .. } if var == from || other == from => {}
            _ => {
                for c in e.children_mut() {
                    rename(c, from, to);
                }
            }
        }
    }
    fn names(e: &Expr, out: &mut BTreeSet<String>) {
        match e {
            Expr::ParamRef { name } => {
                out.insert(name.clone());
            }
            Expr::Invoke { operation, .. } => {
                out.insert(operation.clone());
            }
            _ => {}
        }
        if let Some(l) = list_of(e) {
            out.insert(l.to_string());
        }
        if let Expr::Distinct { other, .. } = e {
            out.insert(other.clone());
        }
        if let Expr::Spell { var, index, .. } = e {
            out.insert(var.clone());
            out.insert(index.clone());
        }
        if let Expr::Exists { var, .. }
        | Expr::ForAll { var, .. }
        | Expr::Accumulate { var, .. }
        | Expr::ElementsOf { var, .. }
        | Expr::Repeat { var, .. }
        | Expr::Parts { var, .. }
        | Expr::LinkedEach { var, .. }
        | Expr::LinkedSum { var, .. }
        | Expr::Distinct { var, .. } = e
        {
            out.insert(var.clone());
        }
        for c in e.children() {
            names(c, out);
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../model/fixtures");
    let mut files: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .chain(std::fs::read_dir(root.join("gate")).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".ir.json"))
        .collect();
    files.sort();
    let (mut compared, mut held) = ([0usize; 5], [0usize; 5]);
    for f in &files {
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        let mut found = Vec::new();
        expressions(&v, &mut found);
        for e in &found {
            let mut ns = BTreeSet::new();
            names(e, &mut ns);
            ns.insert("no such name".to_string());
            for n in &ns {
                let pairs = [
                    (tuml::expressions::uses(e, n), uses(e, n)),
                    (tuml::expressions::calls(e, n), calls(e, n)),
                    (tuml::expressions::reads(e, n), reads(e, n)),
                    (tuml::expressions::binds(e, n), binds(e, n)),
                ];
                for (k, (generated, oracle)) in pairs.into_iter().enumerate() {
                    assert_eq!(
                        generated,
                        oracle,
                        "{}: walk {k} of {e:?} with {n}",
                        f.display()
                    );
                    compared[k] += 1;
                    held[k] += usize::from(generated);
                }
                let mut theirs = e.clone();
                rename(&mut theirs, n, "renamed");
                let mine = tuml::expr::rename_param(e, n, "renamed");
                assert_eq!(mine, theirs, "{}: renaming {n} in {e:?}", f.display());
                compared[4] += 1;
                held[4] += usize::from(mine != *e);
            }
        }
    }
    // Every walk is compared often, and holds often enough to mean something.
    for k in 0..5 {
        assert!(
            compared[k] > 500 && held[k] > 10,
            "walk {k}: {} compared, {} held",
            compared[k],
            held[k]
        );
    }
}

/// The naming conventions of `model/self/naming.tuml` (`snake`, `plural`,
/// `kebab`), generated (step 35e), back to back with the hand-written Rust
/// they replaced, on every name of every fixture and self model and on
/// names chosen for their edges (acronyms, digits, endings).
#[test]
fn generated_naming_agrees_with_the_hand_written_one() {
    fn snake(name: &str) -> String {
        let mut out = String::new();
        let chars: Vec<char> = name.chars().collect();
        for (i, &c) in chars.iter().enumerate() {
            if c.is_ascii_uppercase() {
                let prev_lower =
                    i > 0 && (chars[i - 1].is_ascii_lowercase() || chars[i - 1].is_ascii_digit());
                let acronym_end = i > 0
                    && chars[i - 1].is_ascii_uppercase()
                    && chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
                if prev_lower || acronym_end {
                    out.push('_');
                }
                out.push(c.to_ascii_lowercase());
            } else {
                out.push(c);
            }
        }
        out
    }
    fn plural(name: &str) -> String {
        let vowel = |c: char| "aeiou".contains(c);
        let chars: Vec<char> = name.chars().collect();
        let n = chars.len();
        if n >= 4 && (name.ends_with("sis") || name.ends_with("xis")) {
            format!("{}es", &name[..name.len() - 2])
        } else if n >= 2 && chars[n - 1] == 'y' && !vowel(chars[n - 2]) {
            format!("{}ies", &name[..name.len() - 1])
        } else if ["s", "x", "z", "ch", "sh"]
            .iter()
            .any(|e| name.ends_with(e))
        {
            format!("{name}es")
        } else {
            format!("{name}s")
        }
    }
    fn names(v: &serde_json::Value, out: &mut BTreeSet<String>) {
        match v {
            serde_json::Value::String(s) => {
                for part in s.split(['.', ' ']) {
                    if !part.is_empty() && part.len() <= 200 {
                        out.insert(part.to_string());
                    }
                }
            }
            serde_json::Value::Array(xs) => xs.iter().for_each(|x| names(x, out)),
            serde_json::Value::Object(m) => m.iter().for_each(|(k, x)| {
                out.insert(k.clone());
                names(x, out)
            }),
            _ => {}
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../model");
    let mut all = BTreeSet::new();
    for dir in ["fixtures", "fixtures/gate"] {
        for f in std::fs::read_dir(root.join(dir)).unwrap() {
            let p = f.unwrap().path();
            if p.to_string_lossy().ends_with(".ir.json") {
                let v: serde_json::Value =
                    serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
                names(&v, &mut all);
            }
        }
    }
    // Every word of the models, and pairs of them joined in camel case.
    for dir in ["self", "domain"] {
        for f in std::fs::read_dir(root.join(dir)).unwrap() {
            let p = f.unwrap().path();
            if !p.to_string_lossy().ends_with(".tuml") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            let words: Vec<&str> = text
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            for pair in words.windows(2) {
                all.insert(pair[0].to_string());
                let mut second = pair[1].to_string();
                if let Some(first) = second.get(..1) {
                    second = first.to_ascii_uppercase() + &second[1..];
                }
                all.insert(format!("{}{second}", pair[0]));
            }
        }
    }
    for name in [
        "",
        "a",
        "A",
        "y",
        "ay",
        "by",
        "IRVersion",
        "HTTPServer",
        "address2Line",
        "itemCount",
        "OrderLine",
        "box",
        "church",
        "wish",
        "quiz",
        "bus",
        "day",
        "category",
        "x1Y",
        "ABC",
        "aBC",
        "Ab",
        "é",
        "Éa",
        "a_b",
        "already_snake",
    ] {
        all.insert(name.to_string());
    }
    let mut compared = 0;
    for n in &all {
        assert_eq!(tuml::naming::snake(n), snake(n), "snake of {n:?}");
        assert_eq!(
            tuml::naming::kebab(n),
            snake(n).replace('_', "-"),
            "kebab of {n:?}"
        );
        let s = snake(n);
        assert_eq!(tuml::naming::plural(&s), plural(&s), "plural of {s:?}");
        assert_eq!(tuml::naming::plural(n), plural(n), "plural of {n:?}");
        compared += 1;
    }
    assert!(compared > 1000, "{compared} names compared");
}

/// The queries of the self metamodels (step 27), generated as Rust methods,
/// give what the gate's definitions give: on every class of every fixture,
/// `list attributes` is the attributes whose upper bound is not 1, the test
/// of the gate's `Ctx.listAttr` (the Lean theorem
/// `listAttributes_are_lists` states the same of the Lean query).
#[test]
fn generated_queries_agree_with_the_gate_on_every_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../model");
    let (mut classes, mut lists) = (0, 0);
    let files = ["fixtures", "fixtures/gate", "domain"]
        .iter()
        .flat_map(|d| std::fs::read_dir(root.join(d)).unwrap())
        .map(|e| e.unwrap().path());
    for p in files {
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        let m = if p.to_string_lossy().ends_with(".ir.json") {
            serde_json::from_str::<Model>(&text).ok()
        } else if p.extension().is_some_and(|x| x == "tuml") {
            tuml::parse(&text).ok()
        } else {
            None
        };
        let Some(m) = m else {
            continue;
        };
        for c in &m.classes {
            let expected: Vec<&str> = c
                .attrs
                .iter()
                .filter(|a| a.multiplicity.upper != Some(1))
                .map(|a| a.id.as_str())
                .collect();
            let got: Vec<&str> = c.list_attributes().iter().map(|a| a.id.as_str()).collect();
            assert_eq!(got, expected, "{}: {}", p.display(), c.id);
            classes += 1;
            lists += got.len();
        }
    }
    assert!(
        classes > 50 && lists > 10,
        "{classes} classes, {lists} lists"
    );
}

/// The change loop of `model/self/process.tuml` (step 27), generated: the
/// events fire as its transitions say, and the round limit is a guard
/// (QED-SRS-1 rounds within the limit, QED-SRS-2 written only when
/// accepted).
#[test]
fn the_generated_change_loop_follows_its_state_machine() {
    use tuml::process::{Change, Progress};
    let mut run = Change {
        limit: 2,
        ..Change::initial()
    };
    assert_eq!((run.round, run.progress.clone()), (0, Progress::Proposing));
    assert!(!run.check(0), "nothing to check before a proposal");
    assert!(!run.exhaust(), "rounds are left");
    assert!(run.propose());
    assert!(!run.propose(), "one proposal at a time");
    assert!(run.check(3), "errors: the source proposes again");
    assert_eq!(run.progress, Progress::Proposing);
    assert!(run.propose());
    assert_eq!(run.round, 2);
    assert!(
        !run.check(-1) && !run.check(10_001),
        "a count outside its range"
    );
    assert_eq!(run.progress, Progress::Checking);
    assert!(run.check(1));
    assert!(!run.propose(), "the limit is reached");
    assert!(run.exhaust());
    assert_eq!(run.progress, Progress::Abandoned);
    assert!(
        !run.propose() && !run.run_out(),
        "an abandoned run stays so"
    );
    let mut run = Change::initial();
    assert!(run.propose() && run.check(0));
    assert_eq!(run.progress, Progress::Accepted);
    assert!(run.rounds_stay_within_the_limit());
}

/// qed's own requirements (step 27): every software requirement of the
/// self models is cited by a proof or a test that gives evidence for it,
/// and every requirement cited exists.
#[test]
fn every_requirement_of_qed_has_evidence() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut written = BTreeSet::new();
    for e in std::fs::read_dir(root.join("model/self")).unwrap() {
        let text = std::fs::read_to_string(e.unwrap().path()).unwrap();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("Requirement \"QED-") {
                let label = rest.split('"').next().unwrap();
                written.insert(format!("QED-{label}"));
            }
        }
    }
    let mut sources = Vec::new();
    for dir in [
        "lean/Qed",
        "lean/Qed/Gate",
        "lean/Qed/Gate/Expressions",
        "crates/model/tests",
    ] {
        for e in std::fs::read_dir(root.join(dir)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "lean" || x == "rs") {
                // Comments break lines: read a label across a line break.
                let text = std::fs::read_to_string(&p).unwrap();
                let joined: Vec<&str> = text
                    .split_whitespace()
                    .filter(|w| !matches!(*w, "///" | "//" | "--" | "/-" | "-/"))
                    .collect();
                sources.push(joined.join(" "));
            }
        }
    }
    let all = sources.join("\n");
    for label in written.iter().filter(|l| l.starts_with("QED-SRS-")) {
        assert!(
            all.contains(label.as_str()),
            "{label}: no proof or test cites it"
        );
    }
    // A citation is a label: the prefix and a number.
    let mut cited = 0;
    for (i, _) in all.match_indices("QED-SRS-") {
        let rest = &all[i..];
        if !rest["QED-SRS-".len()..].starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        assert!(
            written.iter().any(|w| rest.starts_with(w.as_str())),
            "a citation of a requirement that is not written: {}",
            &rest[..rest.len().min(60)]
        );
        cited += 1;
    }
    assert!(cited >= 5, "{cited} citations");
}

/// Queries of the self metamodels with parameters and orderings (step 27):
/// what the generated methods give, against the same question asked by hand.
#[test]
fn generated_queries_with_parameters_and_orderings_answer_as_written() {
    use tuml::psm::{Component, ComponentKind, DeployTarget, Deployment};
    let component = |name: &str, replicas: i64| Component {
        name: name.into(),
        kind: ComponentKind::Service,
        image: String::new(),
        port: None,
        replicas,
        cpu_millicores: None,
        memory_mebibytes: None,
        settings: Vec::new(),
    };
    let d = Deployment {
        target: DeployTarget::Compose,
        components: vec![
            component("a", 1),
            component("b", 3),
            component("c", 2),
            component("d", 3),
        ],
    };
    let names = |found: Vec<&Component>| found.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
    // Highest first; equal replicas keep the order of the list.
    assert_eq!(names(d.replicated_components(2).unwrap()), ["b", "d", "c"]);
    assert_eq!(
        d.replicated_components(0),
        None,
        "outside the parameter's range"
    );
    assert_eq!(d.replicated_components(101), None);
    // An attribute by its name, on every class of the domain models.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../model/domain");
    for e in std::fs::read_dir(root).unwrap() {
        let p = e.unwrap().path();
        let Ok(m) = tuml::parse(&std::fs::read_to_string(&p).unwrap()) else {
            continue;
        };
        for c in &m.classes {
            for a in &c.attrs {
                assert_eq!(c.attributes_named(&a.name), Some(vec![a]), "{}", a.id);
            }
            assert_eq!(c.attributes_named("no such attribute"), Some(vec![]));
        }
    }
}

/// The rules of `model/self/target.tuml` (step 28c), generated into Rust:
/// every target model meets them, and the broken target fixture breaks each
/// one whose catalogue entry the gate reports there.
#[test]
fn generated_target_rules_agree_with_the_target_gate() {
    use tuml::target::Target;
    let rules = |t: &Target| -> Vec<(&str, bool)> {
        vec![
            ("T.Covers", t.a_type_holds_every_integer_the_gate_accepts()),
            (
                "T.TypeRange",
                t.types
                    .iter()
                    .all(|ty| ty.a_type_holds_what_its_bits_hold()),
            ),
            ("T.Exact", t.registers_of_their_own_width_list_no_types()),
            (
                "T.Unique",
                t.types_are_listed_once()
                    && t.statuses_and_reserved_words_are_declared_once()
                    && t.a_name_in_code_stands_for_one_type(),
            ),
            ("T.Spelling", t.a_name_in_code_stands_for_one_type()),
            (
                "T.Outcomes",
                t.statuses_cover_what_a_cartridge_reports() && t.an_outcome_has_one_status(),
            ),
            ("T.Escape", t.reserved_words_are_escaped()),
            (
                "T.Refuses",
                t.fixed_widths_refuse_what_they_cannot_hold() && t.a_construct_is_refused_once(),
            ),
            (
                "T.Emulation",
                t.a_rewrite_is_stated_once()
                    && t.emulations
                        .iter()
                        .all(|e| t.emulations_have_what_they_need(e)),
            ),
            (
                "T.Overflow",
                t.facts
                    .iter()
                    .all(|f| t.overflow_is_impossible_exactly_without_bounds(f)),
            ),
            (
                "T.Idiom",
                t.an_idiom_is_stated_once()
                    && t.idioms
                        .iter()
                        .all(|u| t.iterator_idioms_are_not_emulated(u)),
            ),
            (
                "T.Values",
                t.a_kind_of_value_is_spelled_once()
                    && t.values
                        .iter()
                        .all(|v| t.a_spelling_marks_the_value_it_holds(v)),
            ),
            (
                "T.Fact",
                t.each_thing_is_stated_once()
                    && t.facts.iter().all(|f| t.each_fact_states_one_thing(f)),
            ),
        ]
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut seen = 0;
    for e in std::fs::read_dir(root.join("model/targets")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "tuml") {
            let t = tuml::tuml::target::parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
            for (rule, ok) in rules(&t) {
                assert!(ok, "{}: {rule}", p.display());
            }
            seen += 1;
        }
    }
    assert!(seen >= 5, "the target models");
    let broken: Target = serde_json::from_str(
        &std::fs::read_to_string(root.join("model/fixtures/targets/broken.target.json")).unwrap(),
    )
    .unwrap();
    let expected =
        std::fs::read_to_string(root.join("model/fixtures/targets/broken.expected.json")).unwrap();
    for (rule, ok) in rules(&broken) {
        assert_eq!(!ok, expected.contains(&format!("\"{rule}\"")), "{rule}");
    }
}

/// `… are distinct` (step 28c): the generated rule "every element has its
/// own id" agrees with the gate's S.UniqueId on every IR fixture.
#[test]
fn generated_unique_ids_agree_with_the_gate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../model/fixtures");
    let mut seen = (0, 0);
    for dir in [root.clone(), root.join("gate")] {
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".ir.json") {
                continue;
            }
            let m: Model = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            let expected = dir.join(name.replace(".ir.json", ".expected.json"));
            let refused = std::fs::read_to_string(&expected)
                .map(|t| t.contains("\"S.UniqueId\""))
                .unwrap_or(false);
            assert_eq!(!m.every_element_has_its_own_id(), refused, "{name}");
            if refused {
                seen.1 += 1;
            } else {
                seen.0 += 1;
            }
        }
    }
    assert!(seen.0 > 5 && seen.1 >= 1, "{seen:?}");
}

/// The rules of `model/self/psm.tuml` that decide the platform gate (step
/// 28c), generated into Rust: the shop's platforms meet them, and the broken
/// platform fixture breaks each one whose catalogue entry the gate reports.
#[test]
fn generated_platform_rules_agree_with_the_platform_gate() {
    use tuml::psm::Platform;
    let rules = |p: &Platform| -> Vec<(&str, bool)> {
        vec![
            ("P.Route", p.api.routes_are_distinct()),
            ("P.ForeignKey", p.foreign_keys_join_what_exists()),
            ("P.SecretRef", p.settings_name_declared_secrets()),
            ("P.SecretValue", p.credentials_are_never_written()),
            (
                "P.Replicas",
                p.replicas_are_a_range() && p.services_start_within_the_scaling_bounds(),
            ),
        ]
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../model/fixtures");
    for name in ["shop.local.psm.json", "shop.cloud.psm.json"] {
        let p: Platform =
            serde_json::from_str(&std::fs::read_to_string(root.join(name)).unwrap()).unwrap();
        for (rule, ok) in rules(&p) {
            assert!(ok, "{name}: {rule}");
        }
    }
    let broken: Platform = serde_json::from_str(
        &std::fs::read_to_string(root.join("platform/broken.psm.json")).unwrap(),
    )
    .unwrap();
    let expected = std::fs::read_to_string(root.join("platform/broken.expected.json")).unwrap();
    for (rule, ok) in rules(&broken) {
        assert_eq!(!ok, expected.contains(&format!("\"{rule}\"")), "{rule}");
    }
}

/// The rules of `model/self/language.tuml` and `model/self/trace.tuml`
/// (step 28c), generated in Rust, report what the Lean gates report on the
/// broken fixtures: the words of a text (L.Canonical), the next element of a
/// list (X.Order) and rules that take the model a trace is checked against
/// (X.Model, X.Element).
#[test]
fn generated_language_and_trace_rules_agree_with_their_gates() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let l: tuml::language::Language =
        serde_json::from_str(&read("model/fixtures/language/broken.language.json")).unwrap();
    let rules = [
        ("L.Unique", l.a_word_is_listed_once()),
        (
            "L.Spelling",
            l.words.iter().all(|w| w.a_word_is_spelled_canonically()),
        ),
        (
            "L.Grammars",
            l.words.iter().all(|w| w.a_word_is_used_by_a_kind_of_text()),
        ),
        ("L.Types", l.the_type_words_are_the_types_of_the_ir()),
        ("L.Values", l.the_value_words_are_true_and_false()),
        (
            "L.Tolerated",
            l.a_tolerated_phrase_is_listed_once()
                && l.tolerances
                    .iter()
                    .all(|t| t.a_tolerated_phrase_is_not_its_own_canonical_phrase()),
        ),
        (
            "L.Canonical",
            l.tolerances
                .iter()
                .all(|t| l.canonical_phrases_are_made_of_words(t)),
        ),
        (
            "L.Accepted",
            l.tolerances
                .iter()
                .all(|t| l.accepted_phrases_do_not_chain(t)),
        ),
    ];
    let expected = read("model/fixtures/language/broken.expected.json");
    for (rule, ok) in rules {
        assert_eq!(!ok, expected.contains(&format!("\"{rule}\"")), "{rule}");
    }
    let t: tuml::trace::Trace =
        serde_json::from_str(&read("model/fixtures/trace/broken.trace.json")).unwrap();
    let m: tuml::ir::Model = serde_json::from_str(&read("model/fixtures/shop.ir.json")).unwrap();
    let spans = || {
        t.files
            .iter()
            .flat_map(|f| f.spans.iter().map(move |s| (f, s)))
    };
    let rules = [
        ("X.Model", t.a_trace_is_of_its_model(&m)),
        (
            "X.Element",
            spans().all(|(f, s)| t.spans_are_traced_to_elements_of_the_model(&m, f, s)),
        ),
        ("X.Lines", spans().all(|(_, s)| s.a_span_has_lines())),
        ("X.Order", t.files.iter().all(|f| f.spans_are_in_order())),
    ];
    let expected = read("model/fixtures/trace/broken.expected.json");
    for (rule, ok) in rules {
        assert!(!ok, "{rule} holds of the broken trace");
        assert!(expected.contains(&format!("\"{rule}\"")), "{rule}");
    }
    // The model's own name and every kind of element are elements of it.
    let mut good = t.clone();
    good.model = m.name.clone();
    good.files.truncate(1);
    good.files[0].spans = vec![tuml::trace::Span {
        first: 1,
        last: 1,
        element: m.name.clone(),
        line: 1,
    }];
    assert!(good.a_trace_is_of_its_model(&m));
    let ids = ["Shop", "Customer", "Customer.name", "Order"];
    for id in ids {
        let span = tuml::trace::Span {
            first: 1,
            last: 1,
            element: id.to_string(),
            line: 1,
        };
        assert!(
            good.spans_are_traced_to_elements_of_the_model(&m, &good.files[0], &span),
            "{id}"
        );
    }
}
