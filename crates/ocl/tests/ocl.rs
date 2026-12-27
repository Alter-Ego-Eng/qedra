//! OCL export and import: every model in the repository round-trips, an
//! edit made in OCL comes back as the patch that makes it, and OCL outside
//! qed's two-valued subset is refused with the reason.

use std::fs;
use std::path::{Path, PathBuf};

use qed_model::tuml;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn models(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            models(&p, out);
        } else if p.extension().is_some_and(|e| e == "tuml") {
            out.push(p);
        }
    }
}

fn all() -> Vec<(PathBuf, String)> {
    let mut paths = Vec::new();
    for d in ["model/domain", "model/fixtures", "model/sessions"] {
        models(&root().join(d), &mut paths);
    }
    paths
        .into_iter()
        .filter_map(|p| {
            let text = fs::read_to_string(&p).ok()?;
            tuml::parse(&text).ok()?;
            Some((p, text))
        })
        .collect()
}

#[test]
fn every_model_round_trips() {
    let models = all();
    assert!(models.len() > 20, "only {} models", models.len());
    for (p, text) in &models {
        let m = tuml::parse(text).unwrap();
        let timed = m
            .classes
            .iter()
            .filter_map(|c| c.statemachine.as_ref())
            .any(|sm| sm.transitions.iter().any(|t| t.after.is_some()));
        let reaches = m.classes.iter().flat_map(|c| &c.invariants).any(|r| {
            qed_model::expr::any(&r.expr, &|e| {
                matches!(
                    e,
                    qed_model::ir::Expr::Reachable { .. }
                        | qed_model::ir::Expr::TextTest { .. }
                        | qed_model::ir::Expr::Repeat { .. }
                        | qed_model::ir::Expr::Accumulate { .. }
                )
            })
        });
        // Operations that walk objects (`the parts of`, kind tests).
        let walks = m.operations.iter().flat_map(|o| &o.cases).any(|c| {
            c.kind.is_some()
                || c.condition.iter().chain(&c.result).any(|e| {
                    qed_model::expr::any(e, &|x| matches!(x, qed_model::ir::Expr::Parts { .. }))
                })
        });
        // Texts made from texts (step 35e), anywhere in the model.
        let texts = qed_model::canonical::to_string(&m).is_ok_and(|j| {
            ["\"Concat\"", "\"Slice\"", "\"Lowercase\"", "\"Spell\""]
                .iter()
                .any(|k| j.contains(k))
        });
        // Moments and dates (OCL has no time type).
        let times = qed_model::canonical::to_string(&m)
            .is_ok_and(|j| j.contains("\"prim\": \"Moment\"") || j.contains("\"prim\": \"Date\""));
        if timed || reaches || walks || texts || times {
            // OCL has no time, and no reachability or containment walk in
            // qed's subset: the export refuses, saying so.
            let e = tuml_ocl::export(&m).unwrap_err();
            assert!(e.contains("no OCL form"), "{}: {e}", p.display());
            continue;
        }
        let ocl = tuml_ocl::export(&m).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        tuml_ocl::syntax::parse(&ocl).unwrap_or_else(|e| panic!("{}: {e}\n{ocl}", p.display()));
        let r = tuml_ocl::import(text, &ocl).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert!(
            r.patch.is_none(),
            "{}: the export does not read back as the model:\n{}",
            p.display(),
            r.patch.unwrap()
        );
    }
}

fn pump() -> String {
    fs::read_to_string(root().join("model/domain/pump.tuml")).unwrap()
}

#[test]
fn edits_in_ocl_come_back_as_a_patch() {
    let text = pump();
    let ocl = tuml_ocl::export(&tuml::parse(&text).unwrap()).unwrap();
    let edits = [
        ("self.alarmCount <= 9", "self.alarmCount <= 12"),
        (
            "inv neverMoreThanProgrammed: (self.delivered + self.remaining) <= 5000",
            "inv neverMoreThanProgrammed: (self.delivered + self.remaining) <= 5000\ninv rateBelowLimit: self.rate <= 1200",
        ),
        (
            "(self.remaining@pre > 100) and",
            "(self.remaining@pre > 150) and",
        ),
        ("dose <= 100", "dose <= 50"),
        (
            "context Pump::alarmCount : Integer\ninit: 0",
            "context Pump::alarmCount : Integer\ninit: 1",
        ),
    ];
    for (from, to) in edits {
        assert!(ocl.contains(from), "{from}");
        let edited = ocl.replace(from, to);
        let r = tuml_ocl::import(&text, &edited).unwrap_or_else(|e| panic!("{to}: {e}"));
        let patch = r.patch.unwrap_or_else(|| panic!("{to}: no patch"));
        let applied = tuml::apply(&text, &patch).unwrap_or_else(|e| panic!("{e}\n{patch}"));
        assert_eq!(tuml_ocl::export(&applied).unwrap(), edited, "{to}\n{patch}");
    }
}

#[test]
fn ocl_outside_the_subset_is_refused_with_the_reason() {
    let text = pump();
    let cases = [
        ("inv a: self.rate <> null", "two-valued"),
        ("inv a: self.rate.oclIsUndefined()", "two-valued"),
        ("inv a: let x = self.rate in x > 0", "\"let\""),
        ("inv a: self.rate / 2 > 0", "no division"),
        ("inv a: self.rate div 2 > 0", "no division"),
        ("inv a: self.rate > 0 xor self.delivered > 0", "xor"),
        (
            "inv a: if self.rate > 0 then true else false endif",
            "qed chooses between values",
        ),
        (
            "inv a: Pump.allInstances()->size() > 0",
            "allInstances() is outside",
        ),
        (
            "inv a: self.rate@pre > 0",
            "only in an event's postcondition",
        ),
        // Navigation reads attributes of objects; Pump holds no patient.
        ("inv a: self.patient.name = 'x'", "has no attribute patient"),
        ("inv a: Set{1, 2}->size() = 2", "collection literals"),
        ("def: twice : Integer = self.rate * 2", "\"def\""),
        ("inv: self.rate > 0", "needs a name"),
        ("inv a: self.missing > 0", "no attribute missing"),
        ("inv a: Alarm::Fire = self.alarm", "no value Fire"),
    ];
    for (constraint, reason) in cases {
        let ocl = format!("context Pump\n{constraint}\n");
        match tuml_ocl::import(&text, &ocl) {
            Ok(r) => panic!("{constraint}: accepted\n{:?}", r.patch),
            Err(e) => assert!(e.contains(reason), "{constraint}: {e}"),
        }
    }
    let other = [
        ("context Nobody\ninv a: true\n", "no class Nobody"),
        (
            "context Pump::tick(dose : Integer)\npre: dose > 0\n",
            "range of a parameter",
        ),
        (
            "context Pump::tick(dose : Integer)\npost tick: self.rate = 0\n",
            "chain",
        ),
    ];
    for (ocl, reason) in other {
        match tuml_ocl::import(&text, ocl) {
            Ok(r) => panic!("{ocl}: accepted\n{:?}", r.patch),
            Err(e) => assert!(e.contains(reason), "{ocl}: {e}"),
        }
    }
}

#[test]
fn operation_contracts_are_read_not_changed() {
    let text = fs::read_to_string(root().join("model/domain/probe.tuml")).unwrap();
    let ocl = tuml_ocl::export(&tuml::parse(&text).unwrap()).unwrap();
    let first = ocl
        .lines()
        .find(|l| l.starts_with("post resultRange: result >= "))
        .expect("an operation with a result range");
    let edited = ocl.replacen(first, &format!("{first} and result <> 7"), 1);
    let e = tuml_ocl::import(&text, &edited).unwrap_err();
    assert!(
        e.contains("operation contracts and queries are changed in qed"),
        "{e}"
    );
}

#[test]
fn queries_are_operations_with_a_body() {
    let text = fs::read_to_string(root().join("model/domain/shop.tuml")).unwrap();
    let ocl = tuml_ocl::export(&tuml::parse(&text).unwrap()).unwrap();
    assert!(
        ocl.contains(
            "context Shop::largeOrders(minimum : Real) : Sequence(Order)\npost body: result = Order.allInstances()->select(order | order.total >= minimum)"
        ),
        "{ocl}"
    );
    assert!(
        ocl.contains("post body: result = Order.allInstances()->collect(order | order.currency)->asOrderedSet()"),
        "{ocl}"
    );
    // Unchanged, they read back as nothing to change; changed, refused.
    assert!(tuml_ocl::import(&text, &ocl).unwrap().patch.is_none());
    let edited = ocl.replace("order.total >= minimum", "order.total > minimum");
    let e = tuml_ocl::import(&text, &edited).unwrap_err();
    assert!(e.contains("queries are changed in qed"), "{e}");
}

#[test]
fn ordered_queries_are_sorted_keeping_equal_keys_in_order() {
    let text = fs::read_to_string(root().join("model/fixtures/bom.tuml")).unwrap();
    let ocl = tuml_ocl::export(&tuml::parse(&text).unwrap()).unwrap();
    // Highest first negates the key: reversing would turn equal keys round.
    assert!(
        ocl.contains("->select(part | part.stock >= minimum)->sortedBy(part | -part.stock)\n"),
        "{ocl}"
    );
    assert!(
        ocl.contains("->sortedBy(part | part.name)->collect(part | part.name)->asOrderedSet()"),
        "{ocl}"
    );
    let texts = text.replace(
        "ordered by the name.",
        "ordered by the name, highest first.",
    );
    let e = tuml_ocl::export(&tuml::parse(&texts).unwrap()).unwrap_err();
    assert!(e.contains("no order of texts from the highest"), "{e}");
}

/// An object that belongs to one of two owners: UML's xor between the
/// associations, written as an invariant and read back unchanged.
#[test]
fn the_owners_of_a_class_are_an_invariant() {
    let text = fs::read_to_string(root().join("model/fixtures/site.tuml")).unwrap();
    let ocl = tuml_ocl::export(&tuml::parse(&text).unwrap()).unwrap();
    assert!(
        ocl.contains("\ninv oneOwner: self.floor->size() + self.wall->size() = 1\n"),
        "{ocl}"
    );
    let edited = ocl.replace("self.wall->size() = 1", "self.wall->size() = 2");
    let e = tuml_ocl::import(&text, &edited).unwrap_err();
    assert!(e.contains("the owners of Load differ"), "{e}");
}

/// A transition may change a list more than once, one change after the other.
#[test]
fn every_update_of_a_list_is_written_and_read() {
    let text = "Model Basket, version 1.

A Basket has:
  - items: list of at most 8 integer from 0 to 50

State machine Filling for a Basket:
  - states: Open (initial)
  - on put with weight (integer from 0 to 50), Open becomes Open, then clear the items and add the weight to the items and add 7 to the items
  - on fill, Open becomes Open if the number of the items is less than 6, then add 1 to the items and add 2 to the items
";
    let ocl = tuml_ocl::export(&tuml::parse(text).unwrap()).unwrap();
    for list in [
        "self.items = Sequence{}->append(weight)->append(7)",
        "self.items = self.items@pre->append(1)->append(2)",
    ] {
        assert!(ocl.contains(list), "{list}\n{ocl}");
    }
    let same = tuml_ocl::import(text, &ocl).unwrap();
    assert!(same.patch.is_none(), "{}", same.patch.unwrap());
    // Edited in OCL, the order is kept.
    let edited = ocl.replace("->append(weight)->append(7)", "->append(7)->append(weight)");
    let patch = tuml_ocl::import(text, &edited).unwrap().patch.unwrap();
    let applied = tuml::apply(text, &patch).unwrap_or_else(|e| panic!("{e}\n{patch}"));
    assert_eq!(tuml_ocl::export(&applied).unwrap(), edited, "{patch}");
}
