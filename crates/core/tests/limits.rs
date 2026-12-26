//! What a program that takes models from outside relies on: no text ends it,
//! every call ends in its time, a panic is a failure, and nothing passes
//! without a gate.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use qed_core::gate::{Gate, ProcessGate, Question};
use qed_core::library::{
    Failure, FailureKind, Library, Operations as _, Settings, Verdict, settings,
};
use qed_core::{Error, Workspace};
use qed_model::clock::Limit;

const MODEL: &str =
    "Model M, version 1.\n\nA Box has:\n  - size: integer from 0 to 9, initially 0\n";

fn gateless(texts: &[(&str, &str)], change: impl FnOnce(&mut Settings)) -> Library {
    let mut s = settings();
    s.gateless = true;
    change(&mut s);
    Library::open(Workspace::new(texts.iter().copied()), s).unwrap()
}

/// A gate that does as it is told.
struct Told(fn(&Limit) -> qed_core::Result<String>);

impl Gate for Told {
    fn name(&self) -> String {
        "told".into()
    }
    fn ask(&self, _: Question, _: &str, limit: Option<&Limit>) -> qed_core::Result<String> {
        (self.0)(limit.expect("a call has a limit"))
    }
}

fn told(milliseconds: i64, answer: fn(&Limit) -> qed_core::Result<String>) -> Library {
    let mut s = settings();
    s.milliseconds = milliseconds;
    Library::with_gate(
        Workspace::new([("m.tuml", MODEL)]),
        Some(Arc::new(Told(answer))),
        s,
    )
    .unwrap()
}

#[test]
fn without_a_gate_nothing_passes() {
    let l = gateless(&[("m.tuml", MODEL)], |_| {});
    let c = l.check("m.tuml", &[]).unwrap();
    assert_eq!((c.verdict, c.gate), (Verdict::NotChecked, None));
    let json: serde_json::Value = serde_json::from_str(&c.json).unwrap();
    assert_eq!(
        (&json["passes"], &json["checked"]),
        (&false.into(), &false.into())
    );
    // What needs no gate is given.
    let a = l.apply("m.tuml", "Patch for M, version 1.\n\nAdd:\n  A Lid has:\n    - hue: text of at most 9 characters\n", false).unwrap();
    assert_eq!(a.verdict, Verdict::NotChecked);
    assert!(a.text.unwrap().contains("A Lid has:"));
}

#[test]
fn a_result_says_which_gate_answered() {
    let l = told(60_000, |_| Ok("[]".into()));
    let c = l.check("m.tuml", &[]).unwrap();
    assert_eq!(
        (c.verdict, c.gate.as_deref()),
        (Verdict::Passes, Some("told"))
    );
}

#[test]
fn a_panic_is_a_failure_and_the_library_goes_on() {
    let l = told(60_000, |_| panic!("as told"));
    for _ in 0..2 {
        let e = l.check("m.tuml", &[]).unwrap_err();
        assert_eq!(e.kind, FailureKind::Fault);
        assert!(e.message.contains("as told"), "{}", e.message);
    }
    assert!(l.parse("m.tuml").unwrap().reads);
}

#[test]
fn a_call_ends_at_its_limit_whatever_the_work_does() {
    // Work that never looks at the clock: the caller is answered all the same.
    let l = told(200, |_| {
        std::thread::sleep(Duration::from_secs(5));
        Ok("[]".into())
    });
    let start = Instant::now();
    assert_eq!(
        l.check("m.tuml", &[]).unwrap_err().kind,
        FailureKind::TimeLimit
    );
    assert!(start.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_call_is_stopped_from_outside() {
    static STOPPED: AtomicBool = AtomicBool::new(false);
    let l = told(600_000, |limit| {
        while !limit.is_over() {
            std::thread::sleep(Duration::from_millis(1));
        }
        STOPPED.store(true, Ordering::Relaxed);
        Err(Error::TimeLimit)
    });
    let l = l.watched(Arc::new(|| true));
    assert_eq!(
        l.check("m.tuml", &[]).unwrap_err().kind,
        FailureKind::TimeLimit
    );
    // The work was told too.
    while !STOPPED.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// The gate's process is killed at the limit, not left running.
#[cfg(unix)]
#[test]
fn the_gate_is_killed_at_the_limit() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("qed-slow-gate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (gate, pid) = (dir.join("qed-check"), dir.join("pid"));
    std::fs::write(
        &gate,
        format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && exit 2\necho $$ > {}\nexec sleep 600\n",
            pid.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&gate, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut s = settings();
    s.milliseconds = 2_000;
    let l = Library::with_gate(
        Workspace::new([("m.tuml", MODEL)]),
        Some(Arc::new(ProcessGate::new(&gate))),
        s,
    )
    .unwrap();
    assert_eq!(
        l.check("m.tuml", &[]).unwrap_err().kind,
        FailureKind::TimeLimit
    );
    let pid = std::fs::read_to_string(&pid).unwrap();
    let running = || {
        std::process::Command::new("kill")
            .args(["-0", pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
    };
    let start = Instant::now();
    while running() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "the gate still runs"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_gate_that_cannot_run_is_a_failure() {
    let mut s = settings();
    s.gate = Some("/no/such/qed-check".into());
    let l = Library::open(Workspace::new([("m.tuml", MODEL)]), s).unwrap();
    assert_eq!(
        l.check("m.tuml", &[]).unwrap_err().kind,
        FailureKind::GateFailed
    );
}

/// A text of the depth it is given.
type Shape<'a> = Box<dyn Fn(usize) -> String + 'a>;

/// Texts that recurse: as deep as people write, they give results; up to
/// the limit, results or the end of their time (a deep value is printed
/// slowly); beyond it, the limit refuses them.
#[test]
fn deep_sentences_do_not_end_the_process() {
    let rule = |condition: String| format!("{MODEL}\nRule \"r\" for a Box:\n  {condition}.\n");
    let same = "the size is equal to 1";
    let shapes: Vec<(&str, Shape)> = vec![
        (
            "parentheses",
            Box::new(|n| rule(format!("{}{same}{}", "(".repeat(n), ")".repeat(n)))),
        ),
        ("open", Box::new(|n| rule("(".repeat(n)))),
        ("and", Box::new(|n| rule(vec![same; n].join(" and ")))),
        (
            "plus",
            Box::new(|n| rule(format!("the size{} is equal to 1", " plus 1".repeat(n)))),
        ),
        (
            "times",
            Box::new(|n| rule(format!("the size{} is equal to 1", " times 2".repeat(n)))),
        ),
        (
            "dash",
            Box::new(|n| rule(format!("the size is equal to {}1", "-".repeat(n)))),
        ),
        (
            "minus",
            Box::new(|n| rule(format!("the size{} is equal to 1", " - the size".repeat(n)))),
        ),
        (
            "negative",
            Box::new(|n| rule(format!("the size is equal to {}1", "negative ".repeat(n)))),
        ),
        (
            "not",
            Box::new(|n| {
                rule(format!(
                    "{}{same}{}",
                    "not (".repeat(n / 2),
                    ")".repeat(n / 2)
                ))
            }),
        ),
        (
            "of",
            Box::new(|n| rule(format!("the {}box is equal to 1", "size of the ".repeat(n)))),
        ),
        (
            "for each",
            Box::new(|n| rule(format!("{}{same}", "for each x of the y, ".repeat(n / 2)))),
        ),
        (
            "powers",
            Box::new(|n| rule(format!("2{} is equal to 1", "^2".repeat(n)))),
        ),
        (
            "bars",
            Box::new(|n| rule(format!("{}the size", "|".repeat(n)))),
        ),
        (
            "min",
            Box::new(|n| {
                rule(format!(
                    "{}1{} is equal to 1",
                    "min(".repeat(n),
                    ")".repeat(n)
                ))
            }),
        ),
        (
            "transformation",
            Box::new(|n| {
                format!(
                    "Transformation T, version 1, from Qed to Qed.\n\nMake a Model from a Model:\n  - name: {}\"a\"{}\n",
                    "(".repeat(n),
                    ")".repeat(n)
                )
            }),
        ),
        (
            "otherwise",
            Box::new(|n| {
                format!(
                    "Transformation T, version 1, from Qed to Qed.\n\nMake a Model from a Model:\n  - name: {}\"b\"{}\n",
                    "(\"a\" if the model has a name, otherwise ".repeat(n / 3),
                    ")".repeat(n / 3)
                )
            }),
        ),
        (
            "words of",
            Box::new(|n| {
                format!(
                    "Transformation T, version 1, from Qed to Qed.\n\nMake a Model from a Model:\n  - name: {}the x\n",
                    "the words of ".repeat(n)
                )
            }),
        ),
    ];
    for (name, shape) in &shapes {
        for n in [30, 60, 290, 990, 50_000] {
            let slow = matches!(n, 60 | 290 | 990);
            let text = shape(n);
            let l = gateless(&[("m.tuml", &text), ("base.tuml", MODEL)], |s| {
                s.milliseconds = if slow { 1_000 } else { 600_000 };
                // The most a caller may ask for.
                if n == 990 {
                    s.nesting = 1_000;
                }
            });
            let given = |what: &str, r: Result<(), Failure>| match r {
                Err(e) if slow && e.kind == FailureKind::TimeLimit => {}
                other => other.unwrap_or_else(|e| panic!("{name} {n}, {what}: {e:?}")),
            };
            let checked = l.check("m.tuml", &[]);
            if n == 50_000 {
                let said = &checked.as_ref().unwrap().problems[0].message;
                assert!(said.contains("nests more than 300"), "{name}: {said}");
            }
            given("check", checked.map(drop));
            given("parse", l.parse("m.tuml").map(drop));
            given("fmt", l.fmt("m.tuml", true).map(drop));
            given("ir lower", l.ir_lower("m.tuml").map(drop));
            given("render", l.render("m.tuml").map(drop));
            // The same sentence in a patch.
            if let Some(rule) = text.strip_prefix(MODEL) {
                let rule = rule.trim_start().replace('\n', "\n  ");
                let patch = format!("Patch for M, version 1.\n\nAdd:\n  {}\n", rule.trim_end());
                given("apply", l.apply("base.tuml", &patch, true).map(drop));
            }
        }
    }
    // What was still working at its time limit has stopped.
    #[cfg(target_os = "linux")]
    {
        let start = Instant::now();
        while threads_of_qed() > 0 {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "{} still work",
                threads_of_qed()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The threads of calls, by their names. The other tests' last a moment.
#[cfg(target_os = "linux")]
fn threads_of_qed() -> usize {
    std::fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(|t| std::fs::read_to_string(t.ok()?.path().join("comm")).ok())
        .filter(|name| name.starts_with("qed"))
        .count()
}

/// Each derived value twice the one before: written out, more than any
/// memory holds.
#[test]
fn a_model_that_explodes_is_refused() {
    let mut text = MODEL.to_string();
    let mut before = "size".to_string();
    for i in 0..40u8 {
        let name = format!("s{}{}", (b'a' + i / 26) as char, (b'a' + i % 26) as char);
        text += &format!("\nThe {name} of a Box is the {before} times the {before}.\n");
        before = name;
    }
    let l = gateless(&[("m.tuml", &text)], |_| {});
    let c = l.check("m.tuml", &[]).unwrap();
    assert_eq!(c.verdict, Verdict::Fails);
    assert!(
        c.problems[0].message.contains("too large"),
        "{:?}",
        c.problems
    );
    assert!(l.ir_lower("m.tuml").unwrap().content.is_none());
}

#[test]
fn texts_over_the_limits_are_problems_and_misuse_is_not() {
    let l = gateless(&[("m.tuml", MODEL)], |s| s.text_bytes = 20);
    let p = l.parse("m.tuml").unwrap();
    assert!(!p.reads && p.problems[0].message.contains("more than the 20"));
    let l = gateless(&[("m.tuml", MODEL)], |s| s.total_bytes = 20);
    assert!(!l.parse("m.tuml").unwrap().reads);
    let l = gateless(&[("m.tuml", MODEL)], |_| {});
    for e in [
        l.check("other.tuml", &[]).unwrap_err(),
        l.check("m.tuml", &["nowhere".into()]).unwrap_err(),
        l.generate("m.tuml", "nowhere").unwrap_err(),
    ] {
        assert_eq!(e.kind, FailureKind::Misuse, "{}", e.message);
    }
    let mut s = settings();
    s.milliseconds = 0;
    assert!(Library::open(Workspace::new([("m.tuml", MODEL)]), s).is_err());
}

#[test]
fn a_profile_runs_no_program() {
    let profile = "name = \"p\"\ncartridges = [\"plates\"]\n\n[commands.plates]\nprogram = [\"touch\", \"/tmp/qed-was-run\"]\n";
    let l = gateless(&[("m.tuml", MODEL), ("profiles/p.toml", profile)], |_| {});
    let e = l.generate("m.tuml", "p").unwrap_err();
    assert_eq!(e.kind, FailureKind::Misuse);
    assert!(e.message.contains("runs none"), "{}", e.message);
}

/// Models with pieces cut, doubled and swapped: every one gives a result.
#[test]
fn damaged_texts_give_results() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../model/domain/pump.tuml");
    let model = std::fs::read_to_string(root).unwrap();
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let words: Vec<&str> = model.split_inclusive(char::is_whitespace).collect();
    for _ in 0..150 {
        let mut w = words.clone();
        for _ in 0..1 + next(4) {
            let (i, j) = (next(w.len()), next(w.len()));
            match next(4) {
                0 => {
                    w.remove(i);
                }
                1 => w.insert(i, words[j]),
                2 => w.swap(i, j),
                _ => w.truncate(i.max(1)),
            }
        }
        let text = w.concat();
        let l = gateless(&[("m.tuml", &text)], |s| s.milliseconds = 600_000);
        l.check("m.tuml", &[])
            .unwrap_or_else(|e| panic!("{e:?}\n{text}"));
        l.apply("m.tuml", &text, true)
            .unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    }
}

#[test]
fn many_threads_share_one_library() {
    let l = gateless(&[("m.tuml", MODEL)], |s| s.milliseconds = 600_000);
    let expected = l.check("m.tuml", &[]).unwrap();
    std::thread::scope(|s| {
        for _ in 0..16 {
            s.spawn(|| {
                for _ in 0..8 {
                    assert_eq!(l.check("m.tuml", &[]).unwrap(), expected);
                }
            });
        }
    });
}
