//! Back to back (step 56c): the package the transformations
//! `model/transformations/tool-server.tuml` and `python-mcp.tuml` make is,
//! byte for byte, the one the hand-written printer they replaced wrote.
//! That printer was compared with them on every model of the repository, of
//! the documentation and of the tests, each also with tools made of its
//! classes and attributes, under several profiles, then retired on
//! 2026-12-26; what it wrote is recorded in `back_to_back.txt`, one line a
//! package: a digest of the model's text, the profile, a digest of the
//! package, then where the model was.
//!
//! A model whose text changed since has no record and is not compared. A
//! change meant to change the Python is recorded again with `QED_BLESS=1`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_python_mcp::PythonMcp;
use qed_model::ir::{AttrKind, Attribute, Model, Operation, Parameter, TypeRef};

const RECORD: &str = "crates/cartridges/python-mcp/tests/back_to_back.txt";

/// The profiles a package is recorded under, by name: `TOOL` is the first
/// tool of the model.
const PROFILES: &[(&str, &str)] = &[
    ("plain", "library = \"calc\"\n"),
    (
        "wrapped",
        "library = \"my.library\"\nwrapper = \"another.wrapper\"\nserver = \"A \\\"server\\\"\"\ncontext = \"my_app.workspace:current\"\ncontext_keyword = \"ws\"\nline_length = 100\nworker_tools = [\"TOOL\"]\n[mcp.sets]\ncore = [\"TOOL\"]\n[[mcp.options]]\nname = \"zz_detail\"\ndescription = \"How much the answer says.\"\nvalues = [\"brief\", \"full\"]\ndefault = \"brief\"\n[mcp.tools.TOOL]\nfunction = \"do_it\"\neffect = \"destructive\"\nopen_world = true\n",
    ),
    (
        "optional",
        "library = \"zlib\"\nline_length = 120\n[mcp.tools.TOOL]\noptional_result = true\neffect = \"writer\"\n",
    ),
];

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

/// FNV-1a, 64 bits: enough to tell two texts apart, and the same on every
/// platform.
fn digest(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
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

/// Every domain model and fixture of the repository and every ```tuml
/// example of the documentation, with where it is.
fn models() -> Vec<(String, String)> {
    let mut files = Vec::new();
    for dir in ["model/domain", "model/fixtures"] {
        walk(&root().join(dir), "tuml", &mut files);
    }
    let mut docs = Vec::new();
    walk(&root().join("docs"), "md", &mut docs);
    files.sort();
    docs.sort();
    let relative = |p: &Path| p.strip_prefix(root()).unwrap_or(p).display().to_string();
    let mut out: Vec<(String, String)> = files
        .iter()
        .map(|p| (relative(p), std::fs::read_to_string(p).unwrap()))
        .collect();
    for d in &docs {
        let text = std::fs::read_to_string(d).unwrap();
        let mut block: Option<String> = None;
        for line in text.lines() {
            match &mut block {
                None if line.trim() == "```tuml" => block = Some(String::new()),
                Some(b) if line.trim() == "```" => {
                    out.push((relative(d), std::mem::take(b)));
                    block = None;
                }
                Some(b) => {
                    b.push_str(line);
                    b.push('\n');
                }
                None => {}
            }
        }
    }
    out
}

/// An attribute as a parameter.
fn parameter(a: &Attribute) -> Parameter {
    let list = a.multiplicity.upper != Some(1);
    Parameter {
        default_length: a.default_length,
        named_kind: a.named_kind.clone(),
        sensitivity: a.sensitivity.clone(),
        name: a.name.clone(),
        r#type: a.r#type.clone(),
        range: a.range.clone(),
        length: a.length,
        capacity: if list { a.multiplicity.upper } else { None },
        unit: a.unit.clone(),
        decimals: a.decimals,
        minimum_length: a.minimum_length,
        fewest: (list && a.multiplicity.lower > 0).then_some(a.multiplicity.lower),
        format: a.format.clone(),
    }
}

/// The model itself, then one model for each of its classes with two tools:
/// one takes an object, the other its attributes and gives the last.
fn grown(model: &Model) -> Vec<Model> {
    let text = "Model M, version 1.\n\nOperation try with value (integer from 0 to 9) gives integer from 0 to 9.\n> Tries a value.\n";
    let tool = qed_model::tuml::parse(text).unwrap().operations.remove(0);
    let mut out = vec![model.clone()];
    for c in &model.classes {
        let named = |verb: &str| Operation {
            id: format!("{verb}{}", c.name),
            name: format!("{verb}{}", c.name),
            ..tool.clone()
        };
        let mut take = named("take");
        take.params[0].r#type = TypeRef::ClassTypeRef {
            target: c.id.clone(),
        };
        take.params[0].range = None;
        let mut make = named("make");
        let values = c.attrs.iter().filter(|a| a.kind == AttrKind::Value);
        make.params = values.map(parameter).collect();
        if let Some(p) = make.params.last() {
            make.result = Parameter {
                name: "result".into(),
                ..p.clone()
            };
        }
        for op in [take, make] {
            out.push(Model {
                operations: vec![op],
                ..model.clone()
            });
        }
    }
    out
}

/// The files of the package of a model under a profile, as one text, when
/// the cartridge accepts it.
fn package(model: &Model, settings: &str) -> Option<String> {
    let model = qed_model::lowering::lower(model);
    let mut tools = model.operations.iter();
    let tool = tools.find(|o| o.cases.is_empty() && o.context.is_none())?;
    let settings = settings.replace("TOOL", &qed_model::naming::snake(&tool.name));
    let text = format!("name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\n{settings}");
    let profile = qed_mda::Profile::parse(&text).unwrap();
    let mut out = Emitter::default();
    let input = Input {
        used: &[],
        model: &model,
        profile: "mcp",
        platform: None,
        cartridges: &["python-mcp".to_string()],
        settings: Some(&profile),
    };
    PythonMcp.generate(&input, &mut out).ok()?;
    let files = out.files().iter();
    Some(
        files
            .map(|(name, body)| format!("{name}\n{body}"))
            .collect(),
    )
}

/// The digest of what every package of a model holds under a profile: none
/// when the cartridge accepts none of them.
fn packages(model: &Model, settings: &str) -> Option<String> {
    let all: String = grown(model)
        .iter()
        .filter_map(|m| package(m, settings))
        .collect();
    (!all.is_empty()).then(|| digest(&all))
}

#[test]
fn the_transformations_write_what_the_retired_printer_wrote() {
    let path = root().join(RECORD);
    let bless = std::env::var_os("QED_BLESS").is_some();
    let mut record: BTreeMap<(String, String), String> = BTreeMap::new();
    if !bless {
        for l in std::fs::read_to_string(&path).unwrap().lines() {
            let mut w = l.split(' ').map(str::to_string);
            let (model, profile) = (w.next().unwrap(), w.next().unwrap());
            record.insert((model, profile), w.next().unwrap());
        }
    }
    let mut lines = BTreeMap::new();
    let mut compared = 0;
    for (at, text) in models() {
        let Ok(model) = qed_model::tuml::parse(&text) else {
            continue;
        };
        for (name, settings) in PROFILES {
            let key = (digest(&text), name.to_string());
            if bless {
                if let Some(d) = packages(&model, settings) {
                    lines.insert(key, format!("{d} {at}"));
                }
            } else if let Some(was) = record.get(&key) {
                assert_eq!(
                    packages(&model, settings).as_ref(),
                    Some(was),
                    "{at}, profile {name}: the packages differ from the record"
                );
                compared += 1;
            }
        }
    }
    if bless {
        let text: String = lines
            .into_iter()
            .map(|((model, profile), rest)| format!("{model} {profile} {rest}\n"))
            .collect();
        std::fs::write(&path, text).unwrap();
        return;
    }
    assert!(compared >= 100, "only {compared} compared");
}
