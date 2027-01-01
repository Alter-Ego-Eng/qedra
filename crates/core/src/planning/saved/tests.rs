use qed_cartridge_api::{Emitter, Input, bounded, targets};
use qed_model::ir::Model;
use qed_model::plan::{Legibility, SavedObject};
use qed_model::{lowering, tuml};

use super::{STATE, layout, saved};

fn model(text: &str) -> Model {
    lowering::lower(&tuml::parse(text).unwrap())
}

fn told(old: &str, new: &str) -> Vec<SavedObject> {
    let (a, b) = (model(old), model(new));
    saved(&qed_review::compare(&a, &b).unwrap()).unwrap()
}

/// The differences of the first class: `PlaceOther level byte 0 > byte 2`.
fn lines(o: &SavedObject) -> Vec<String> {
    let side = |x: &Option<String>| x.clone().unwrap_or_default();
    (o.differences.iter())
        .map(|m| match m.old.is_some() {
            true => format!(
                "{:?} {}: {} > {}",
                m.difficulty,
                m.about,
                side(&m.old),
                side(&m.new)
            ),
            false => format!("{:?} {}", m.difficulty, m.about),
        })
        .collect()
}

const TANK: &str = "Model Tank, version 1.\n\nA Mode is one of: Off, Fill, Drain.\n\nA Tank has:\n  - level: integer from 0 to 200, initially 0\n  - limit: integer from 0 to 200, initially 9\n  - mode: Mode, initially Off\n\nState machine Life for a Tank:\n  - states: Idle (initial), Busy\n  - on start, Idle becomes Busy\n";

fn change(from: &str, to: &str) -> SavedObject {
    let new = TANK.replace(from, to);
    assert_ne!(new, TANK, "{from}");
    told(TANK, &new).remove(0)
}

#[test]
fn an_object_of_the_same_structure_reads_as_before() {
    let same = told(TANK, TANK).remove(0);
    assert_eq!(same.legibility, Legibility::Legible);
    assert!(same.differences.is_empty());
    // A wider range in the same type, and a value after the others.
    let wider = change(
        "level: integer from 0 to 200",
        "level: integer from 0 to 250",
    );
    assert_eq!(
        (wider.legibility, wider.differences.len()),
        (Legibility::Legible, 0)
    );
    let more = change("Fill, Drain", "Fill, Drain, Rinse");
    assert_eq!(more.legibility, Legibility::Legible);
    assert_eq!(lines(&more), ["ValueUnheard Rinse of mode"]);
}

#[test]
fn a_range_that_needs_a_wider_type_moves_the_others() {
    let o = change(
        "limit: integer from 0 to 200",
        "limit: integer from 0 to 900",
    );
    assert_eq!(o.legibility, Legibility::Misread);
    assert_eq!(
        lines(&o),
        [
            "PlaceOther level: byte 0 > byte 2",
            "TypeOther limit: uint8_t > uint16_t",
            "PlaceOther mode",
            "PlaceOther life",
        ]
    );
}

#[test]
fn a_value_between_others_changes_their_numbers() {
    let o = change("Off, Fill", "Off, Rinse, Fill");
    assert_eq!(o.legibility, Legibility::Misread);
    assert_eq!(
        lines(&o),
        [
            "NumberOther Fill of mode: 1 > 2",
            "NumberOther Drain of mode: 2 > 3",
            "ValueUnheard Rinse of mode",
        ]
    );
    let o = change("Idle (initial), Busy", "Idle (initial), Waiting, Busy");
    assert_eq!(
        lines(&o),
        [
            "NumberOther Busy of life: 1 > 2",
            "ValueUnheard Waiting of life"
        ]
    );
}

#[test]
fn a_value_that_may_not_be_allowed_is_read_all_the_same() {
    let o = change(
        "level: integer from 0 to 200",
        "level: integer from 0 to 150",
    );
    assert_eq!(o.legibility, Legibility::Restricted);
    assert_eq!(
        lines(&o),
        ["LimitsNarrower level: from 0 to 200 > from 0 to 150"]
    );
    let o = change("Fill, Drain", "Fill");
    assert_eq!(o.legibility, Legibility::Restricted);
    assert_eq!(lines(&o), ["ValueRefused Drain of mode"]);
}

#[test]
fn fields_that_come_and_go_are_told() {
    let o = change(
        "  - limit",
        "  - speed: integer from 0 to 9, initially 0\n  - limit",
    );
    assert_eq!(o.legibility, Legibility::Misread);
    assert_eq!(
        lines(&o),
        [
            "FieldNeeded speed",
            "PlaceOther limit: byte 1 > byte 2",
            "PlaceOther mode",
            "PlaceOther life",
        ]
    );
    let o = change("  - limit: integer from 0 to 200, initially 9\n", "");
    assert_eq!(
        lines(&o),
        ["PlaceOther mode", "PlaceOther life", "FieldGone limit"]
    );
}

#[test]
fn a_list_moves_its_count() {
    let bin = |n: usize| {
        format!(
            "Model Bin, version 1.\n\nA Bin has:\n  - parts: list of at most {n} integer from 0 to 9\n"
        )
    };
    let more = told(&bin(4), &bin(6)).remove(0);
    assert_eq!(more.legibility, Legibility::Misread);
    assert_eq!(lines(&more), ["PlaceOther parts"]);
    let fewer = told(&bin(6), &bin(4)).remove(0);
    assert_eq!(
        lines(&fewer),
        [
            "PlaceOther parts",
            "LimitsNarrower parts: at most 6 > at most 4"
        ]
    );
}

#[test]
fn classes_that_come_and_go() {
    let other = TANK
        .replace("Tank", "Vat")
        .replace("Model Vat", "Model Tank");
    let both = format!("{TANK}\nA Valve has:\n  - open: boolean, initially false\n");
    let all: Vec<_> = (told(TANK, &both).into_iter())
        .map(|o| (o.name, o.legibility))
        .collect();
    assert_eq!(
        all,
        [
            ("Tank".to_string(), Legibility::Legible),
            ("Valve".to_string(), Legibility::Unsaved)
        ]
    );
    assert_eq!(told(&both, TANK)[1].legibility, Legibility::Abandoned);
    // Without a statement of it, another name is another class.
    assert!(!told(TANK, &other).is_empty());
}

/// The members are those of the generated header: their types, their order.
#[test]
fn the_layout_is_the_one_of_the_generated_header() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let mut seen = 0;
    for dir in ["model/domain", "model/fixtures"] {
        for f in std::fs::read_dir(format!("{root}/{dir}")).unwrap() {
            let path = f.unwrap().path();
            if path.extension().is_none_or(|x| x != "tuml") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let Ok(m) = tuml::parse(&text) else {
                continue;
            };
            let m = lowering::lower(&m);
            let Ok(classes) = bounded::classes(&m, targets::c()) else {
                continue;
            };
            let input = Input {
                used: &[],
                model: &m,
                profile: "embedded",
                platform: None,
                cartridges: &["c-embedded".to_string()],
                settings: None,
            };
            let mut out = Emitter::default();
            let c = qed_codegen::find("c-embedded").unwrap();
            if c.generate(&input, &mut out).is_err() {
                continue;
            }
            let header = (out.files().iter())
                .find(|(p, _)| p.ends_with(".h"))
                .map(|(_, b)| b.clone())
                .unwrap();
            let mut structures = header.split("typedef struct {").skip(1);
            for class in &classes {
                let body = structures.next().unwrap().split("\n}").next().unwrap();
                let written: Vec<&str> = (body.lines())
                    .map(str::trim)
                    .filter(|l| l.ends_with(';') && !l.starts_with(['*', '/']))
                    .collect();
                let ours = layout(&m, class);
                assert_eq!(written.len(), ours.len(), "{}\n{body}", path.display());
                for (w, o) in written.iter().zip(&ours) {
                    let enumeration = m.enums.iter().any(|e| e.id == o.of) || o.of == STATE;
                    let name = targets::escape(targets::c(), &o.name.replace(' ', "_"));
                    let count = if o.id.ends_with("#count") {
                        "_count"
                    } else {
                        ""
                    };
                    assert!(w.contains(&format!(" {name}{count}")), "{w} is not {o:?}");
                    assert!(
                        enumeration || w.starts_with(&format!("{} ", o.of)),
                        "{w} is not {o:?}"
                    );
                    seen += 1;
                }
            }
        }
    }
    assert!(seen > 20, "{seen}");
}
