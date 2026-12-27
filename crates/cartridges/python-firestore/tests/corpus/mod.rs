//! The stores the cartridge is compared on: every model of the repository,
//! of its documentation and of its tests, and `tests/stores/*.tuml` for the
//! cases they lack, each as it is and in the parts of it that Firestore can
//! hold, under several profiles.

use std::path::{Path, PathBuf};

use qed_model::ir::{Model, PrimType, TypeRef};

/// The settings a store is made under, by name, with the way each class's
/// key is chosen.
pub const PROFILES: &[(&str, &str, Keys)] = &[
    ("plain", "", Keys::Own),
    (
        "context",
        "context = \"my_app.tenancy:current\"\ndatabase = \"team-a\"\nline_length = 100\n",
        Keys::Versioned,
    ),
    (
        "roles",
        "context = \"tenancy:tenant\"\nclients = \"read\"\nclaim = \"caps\"\nconcurrency = \"version\"\n[firestore.roles.auditor]\nread = [EVERY]\n[firestore.roles.writer]\nread = [FIRST]\nwrite = [EVERY]\n[firestore.roles.nobody]\n",
        Keys::Own,
    ),
    (
        "wide",
        "package = \"kept\"\nconcurrency = \"none\"\nline_length = 120\n",
        Keys::Immutable,
    ),
];

/// How the classes are keyed: by their identifier where they have one, else
/// by ids Firestore makes.
#[derive(Clone, Copy, PartialEq)]
pub enum Keys {
    Own,
    /// Every other class has its version checked.
    Versioned,
    /// Every key is Firestore's, and every other class immutable.
    Immutable,
}

pub fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn walk(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

/// Every model, with where it is.
pub fn models() -> Vec<(String, String)> {
    let relative = |p: &Path| {
        let p = p.strip_prefix(root()).unwrap_or(p);
        p.display().to_string()
    };
    let files = |dirs: &[&str], ext: &str| {
        let mut files = Vec::new();
        for dir in dirs {
            walk(&root().join(dir), ext, &mut files);
        }
        files.sort();
        files
    };
    let mut out = Vec::new();
    let own = "crates/cartridges/python-firestore/tests/stores";
    for p in files(&["model/domain", "model/fixtures", own], "tuml") {
        out.push((relative(&p), std::fs::read_to_string(&p).unwrap()));
    }
    for d in files(&["docs"], "md") {
        let text = std::fs::read_to_string(&d).unwrap();
        for block in text.split("\n```tuml\n").skip(1) {
            let end = block.find("\n```").map_or(block.len(), |i| i + 1);
            out.push((relative(&d), block[..end].to_string()));
        }
    }
    // The models written in the cartridge's tests.
    for t in files(&["crates/cartridges/python-firestore/tests"], "rs") {
        let text = std::fs::read_to_string(&t).unwrap();
        for literal in text.split("\"Model ").skip(1) {
            let mut model = String::from("Model ");
            let mut chars = literal.chars();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => model.push(match chars.next() {
                        Some('n') => '\n',
                        Some(other) => other,
                        None => break,
                    }),
                    c => model.push(c),
                }
            }
            out.push((relative(&t), model));
        }
    }
    out
}

/// The model, then what Firestore can hold of it: without its state
/// machines and the associations it has no form for; with one of its
/// queries at a time.
pub fn grown(model: &Model) -> Vec<Model> {
    let mut held = model.clone();
    for c in &mut held.classes {
        c.statemachine = None;
    }
    held.associations.retain(|a| {
        let single = a.ends.iter().filter(|e| e.multiplicity.upper == Some(1));
        a.ends.len() == 2 && single.count() == 1
    });
    let queries = std::mem::take(&mut held.queries);
    let mut out = vec![model.clone(), held.clone()];
    for q in queries {
        out.push(Model {
            queries: vec![q],
            ..held.clone()
        });
    }
    out
}

/// The profile named, for the classes of a model.
pub fn profile(model: &Model, settings: &str, keys: Keys) -> qed_mda::Profile {
    let names: Vec<String> = model
        .classes
        .iter()
        .map(|c| format!("{:?}", c.name))
        .collect();
    let first = names.first().cloned().unwrap_or_default();
    let mut text = format!(
        "name = \"firestore\"\ncartridges = [\"python-firestore\"]\n\n[firestore]\n{}",
        settings
            .replace("EVERY", &names.join(", "))
            .replace("FIRST", &first)
    );
    for (i, c) in model.classes.iter().enumerate() {
        let own = c
            .attrs
            .iter()
            .filter(|a| matches!(a.r#type, TypeRef::PrimTypeRef { prim: PrimType::Id }));
        text += &format!("[firestore.classes.{}]\n", c.name);
        if keys == Keys::Immutable || own.count() != 1 {
            text += "key = \"generated\"\n";
        }
        if keys == Keys::Immutable && i % 2 == 0 {
            text += "immutable = true\n";
        }
        if keys == Keys::Versioned && i % 2 == 1 {
            text += "concurrency = \"version\"\n";
        }
    }
    qed_mda::Profile::parse(&text).unwrap()
}
