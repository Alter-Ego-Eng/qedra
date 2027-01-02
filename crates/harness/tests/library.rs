//! `qed_core` as a library gives what the command prints, byte for byte: the
//! cases of `bindings/cases.json`, which every binding runs too.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use qed_core::library::{Detail, Library, Operations as _, settings};
use qed_core::{Gate, ProcessGate, Workspace};
use serde_json::Value;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The texts of a directory whose name ends so, by name.
fn texts(directory: &str, ends: &str) -> BTreeMap<String, String> {
    std::fs::read_dir(format!("{ROOT}/{directory}"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(ends))
        .map(|n| (n.clone(), read(&format!("{directory}/{n}"))))
        .collect()
}

struct Case {
    texts: BTreeMap<String, String>,
    file: String,
    patch: Option<String>,
}

fn cases(group: &Value) -> Vec<Case> {
    if let Some(sessions) = group["sessions"].as_array() {
        return sessions
            .iter()
            .flat_map(|s| {
                let session = format!("model/sessions/{}", s.as_str().unwrap());
                let model = read(&format!("{session}/model")).trim().to_string();
                let (dir, file) = model.rsplit_once('/').unwrap();
                let file = file.to_string();
                let texts = texts(dir, ".tuml");
                let patches = self::texts(&session, ".tpatch");
                patches.into_values().map(move |patch| Case {
                    texts: texts.clone(),
                    file: file.clone(),
                    patch: Some(patch),
                })
            })
            .collect();
    }
    let directory = group["directory"].as_str().unwrap();
    let files = texts(directory, group["files"].as_str().unwrap());
    let mut all = files.clone();
    if let Some(with) = group["with"].as_str() {
        all.extend(texts(with, ".tuml"));
    }
    for name in group["texts"].as_array().into_iter().flatten() {
        let name = name.as_str().unwrap();
        all.insert(name.to_string(), read(&format!("{directory}/{name}")));
    }
    if group["profiles"].as_bool() == Some(true) {
        let profiles = texts("profiles", ".toml");
        all.extend(
            profiles
                .into_iter()
                .map(|(n, t)| (format!("profiles/{n}"), t)),
        );
    }
    files
        .into_keys()
        .map(|file| {
            let mut texts = all.clone();
            if group["facts"].as_bool() == Some(true) {
                // The facts of a model are beside it.
                let beside = file.replace(".tuml", ".json");
                texts.insert("facts.json".into(), read(&format!("{directory}/{beside}")));
            }
            Case {
                texts,
                file,
                patch: None,
            }
        })
        .collect()
}

/// What the command prints or writes, with the files under `out`.
fn command(case: &Case, call: &Value, gate: &str) -> (String, BTreeMap<String, String>) {
    let dir = std::env::temp_dir().join(format!("qed-library-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let write = |name: &str, text: &str| {
        let p = dir.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    for (n, t) in &case.texts {
        write(n, t);
    }
    if let Some(p) = &case.patch {
        write("patch", p);
    }
    let args = call["command"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap().replace("{file}", &case.file));
    let out = Command::new(env!("CARGO_BIN_EXE_qed"))
        .args(args)
        .current_dir(&dir)
        .env("QED_CHECK", gate)
        .output()
        .unwrap();
    let said = match call["written"].as_str() {
        None => String::from_utf8(out.stdout).unwrap(),
        // A command that refuses writes nothing.
        Some(_) if !out.status.success() => String::new(),
        Some(f) => std::fs::read_to_string(dir.join(f.replace("{file}", &case.file))).unwrap(),
    };
    let mut files = BTreeMap::new();
    // One that refuses after some cartridges has written theirs: not a result.
    if out.status.success() {
        walk(&dir.join("out"), &dir.join("out"), &mut files);
    }
    let _ = std::fs::remove_dir_all(&dir);
    (said, files)
}

fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
    for e in std::fs::read_dir(dir).into_iter().flatten() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(root, &p, out);
        } else {
            let name = p.strip_prefix(root).unwrap().to_str().unwrap();
            out.insert(name.to_string(), std::fs::read_to_string(&p).unwrap());
        }
    }
}

/// What the library gives for the same call.
fn library(l: &Library, case: &Case, call: &Value) -> (String, BTreeMap<String, String>) {
    let a = &call["arguments"];
    let file = case.file.as_str();
    let patch = case.patch.as_deref().unwrap_or_default();
    let profile = a["profile"].as_str().unwrap_or_default();
    let profiles: Vec<String> = a["profiles"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| p.as_str().unwrap().to_string())
        .collect();
    let fix = a["fix"].as_bool().unwrap_or(false);
    // `text:NAME` is the text of that name.
    let named = |v: &Value| match v.as_str().unwrap() {
        "{patch}" => patch.to_string(),
        s => match s.strip_prefix("text:") {
            Some(name) => case.texts[name].clone(),
            None => s.to_string(),
        },
    };
    let mut files = BTreeMap::new();
    let said = match call["operation"].as_str().unwrap() {
        "parse" => l.parse(file).unwrap().json,
        "check" => l.check(file, &profiles).unwrap().json,
        "check_all" => l.check_all(&profiles).unwrap().json,
        "fmt" => {
            let canonical = a["canonical"].as_bool().unwrap_or(false);
            l.fmt(file, canonical).unwrap().text.unwrap_or_default()
        }
        "ir_lower" => l
            .ir_lower(file)
            .unwrap()
            .content
            .map_or(String::new(), |d| d.json),
        "lower" => l
            .lower(file, profile)
            .unwrap()
            .content
            .map_or(String::new(), |d| d.json),
        "render" => l.render(file).unwrap().text.unwrap_or_default(),
        "context" => {
            assert_eq!(a["detail"], "Summary");
            l.context(file, Detail::Summary)
                .unwrap()
                .text
                .unwrap_or_default()
        }
        "generate" => {
            let g = l.generate(file, profile).unwrap();
            files.extend(g.files.into_iter().map(|f| (f.path, f.text)));
            String::new()
        }
        "apply" => l.apply(file, patch, fix).unwrap().json,
        "review" => l.review(file, patch, fix).unwrap().page.unwrap_or_default(),
        "diff" | "diff_patch" => {
            let c = match a["text"].is_string() {
                true => l.diff(file, &named(&a["text"])),
                false => l.diff_patch(file, &named(&a["patch"]), fix),
            };
            let c = c.unwrap();
            match call["gives"].as_str() {
                Some("page") => c.page.unwrap_or_default(),
                _ => c.json,
            }
        }
        "ask" => {
            let limit = a["limit"].as_i64().unwrap_or(0);
            let asked = l.ask(file, &named(&a["question"]), limit).unwrap();
            match call["gives"].as_str() {
                Some("text") => asked.text.unwrap_or_default(),
                _ => asked.json,
            }
        }
        "apply_all" => {
            let patches = a["patches"].as_array().unwrap().iter().map(named);
            let patches: Vec<String> = patches.collect();
            l.apply_all(file, &patches, fix).unwrap().json
        }
        "rebase" => {
            let done = l.rebase(file, &named(&a["patch"]), &named(&a["base"]));
            done.unwrap().patch.unwrap_or_default()
        }
        "evaluate" => {
            let set = |name: &str| a[name].as_bool().unwrap_or(false);
            let facts = &case.texts["facts.json"];
            let e = l.evaluate(file, facts, set("closed"), set("personal"));
            e.unwrap().json
        }
        "inquire" => {
            let facts = &case.texts["facts.json"];
            let closed = a["closed"].as_bool().unwrap_or(false);
            l.inquire(file, facts, closed).unwrap().json
        }
        other => panic!("{other}"),
    };
    (said, files)
}

#[test]
fn the_library_gives_what_the_command_prints() {
    let gate = std::env::var("QED_CHECK")
        .unwrap_or_else(|_| format!("{ROOT}/lean/.lake/build/bin/qed-check"));
    if !Path::new(&gate).exists() {
        eprintln!("skipped: the Lean gate is not built");
        return;
    }
    let groups: Vec<Value> = serde_json::from_str(&read("bindings/cases.json")).unwrap();
    let process: Arc<dyn Gate> = Arc::new(ProcessGate::new(&gate));
    let mut count = 0;
    for group in &groups {
        let calls = group["calls"].as_array().unwrap();
        for (i, case) in cases(group).iter().enumerate() {
            let mut s = settings();
            s.milliseconds = 600_000;
            let l =
                Library::with_gate(Workspace::new(case.texts.clone()), Some(process.clone()), s)
                    .unwrap();
            for call in calls {
                if i > 0 && call["once"].as_bool() == Some(true) {
                    continue;
                }
                let (said, mut files) = command(case, call, &gate);
                if call["gives"] == "files" {
                    assert!(said.lines().all(|l| l.starts_with("wrote ")), "{said}");
                } else {
                    files.clear();
                }
                // `qed check .` names a file with the directory it was given.
                let plain = |said: String| match call["leading"].as_str() {
                    Some(l) => said.replace(l, ""),
                    None => said,
                };
                let said = plain(said);
                let (text, given) = library(&l, case, call);
                let given = (plain(text), given);
                let printed = if call["gives"] == "files" {
                    String::new()
                } else {
                    said
                };
                assert_eq!((printed, files), given, "{} {}", case.file, call["command"]);
                count += 1;
            }
        }
    }
    assert!(count > 150, "{count} cases");
}
