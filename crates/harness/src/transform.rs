//! `qed transform TRANSFORMATION --input FILE...`: run a model
//! transformation written in qed (`model/transformations/*.tuml`) on
//! canonical JSON instances of its source metamodels, and print the result
//! as canonical JSON (step 21). The metamodels are found by their model
//! names: next to the transformation, then in `model/self/`.

use std::path::{Path, PathBuf};

use qed_model::ir::Model;
use qed_model::transformation::Transformation;
use qed_model::{canonical, tuml};

use crate::Result;

/// The metamodel of that name: a `.tuml` model next to the transformation,
/// or in `model/self/`.
fn metamodel(near: &Path, name: &str) -> Result<Model> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(d) = near.parent() {
        dirs.push(d.to_path_buf());
    }
    dirs.push(PathBuf::from("model/self"));
    for d in &dirs {
        let Ok(entries) = std::fs::read_dir(d) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for f in files {
            if f.extension().is_none_or(|x| x != "tuml") {
                continue;
            }
            let text = std::fs::read_to_string(&f)?;
            if !text.starts_with(&format!("Model {name},")) {
                continue;
            }
            // With its packages: `Qed` uses `Expressions` (step 32b).
            let used = tuml::workspace::used_models(&f)?;
            let model = tuml::workspace::parse_file(&f)?;
            return Ok(tuml::workspace::compose(&model, &used));
        }
    }
    Err(format!(
        "no metamodel {name} next to {} or in model/self",
        near.display()
    )
    .into())
}

/// The transformation `text` of `file`, or every error reading it.
pub fn read(file: &str, text: &str) -> Result<Transformation> {
    tuml::transformation::parse_all(text).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(|e| format!("{file}: {e}")).collect();
        lines.join("\n").into()
    })
}

/// A transformation and its metamodels: sources, then target.
pub fn load(file: &str) -> Result<(Transformation, Vec<Model>, Model)> {
    let text = std::fs::read_to_string(file)?;
    let t = read(file, &text)?;
    let near = Path::new(file);
    let sources = t
        .sources
        .iter()
        .map(|s| metamodel(near, s))
        .collect::<Result<Vec<_>>>()?;
    let target = metamodel(near, &t.target)?;
    Ok((t, sources, target))
}

/// `qed check` on a transformation.
pub fn check(file: &str) -> Result<()> {
    let (t, sources, target) = load(file)?;
    let refs: Vec<&Model> = sources.iter().collect();
    qed_transform::check(&t, &refs, &target).map_err(|e| format!("{file}: {e}"))?;
    println!("qed: the transformation {} is well formed", t.name);
    Ok(())
}

pub fn run(file: &str, args: &[&str]) -> Result<()> {
    let mut inputs = Vec::new();
    let mut entry = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--input" => inputs.push(*it.next().ok_or("--input needs a file")?),
            "--entry" => {
                let words = it.next().ok_or("--entry needs a label")?;
                let w: Vec<String> = words.split_whitespace().map(str::to_string).collect();
                entry = Some(qed_model::tuml::names::camel(&w));
            }
            other => return Err(format!("qed transform: unexpected argument {other:?}").into()),
        }
    }
    let (t, sources, target) = load(file)?;
    let values = inputs
        .iter()
        .map(|f| -> Result<serde_json::Value> {
            Ok(serde_json::from_str(&std::fs::read_to_string(f)?)?)
        })
        .collect::<Result<Vec<_>>>()?;
    let refs: Vec<&Model> = sources.iter().collect();
    let out = qed_transform::run_entry(&t, entry.as_deref(), &refs, &target, &values)
        .map_err(|e| format!("{file}: {e}"))?;
    print!("{}", canonical::to_string(&out)?);
    Ok(())
}

/// `qed export --alf MODEL.tuml` (steps 42k, 54c): the model as Alf, made by
/// the transformation `model/transformations/alf.tuml` and printed by the
/// printing grammar `model/grammar/alf.print.ebnf`, both read from the
/// repository. The result is checked against Alf's metamodel before it is
/// printed.
pub fn export_alf(file: &str) -> Result<()> {
    const TRANSFORMATION: &str = "model/transformations/alf.tuml";
    const GRAMMAR: &str = "model/grammar/alf.print.ebnf";
    let model = crate::load_model(file)?;
    let (t, sources, target) = load(TRANSFORMATION)?;
    let refs: Vec<&Model> = sources.iter().collect();
    let input = serde_json::to_value(&model)?;
    let out = qed_transform::run(&t, &refs, &target, &[input])
        .map_err(|e| format!("{TRANSFORMATION}: {e}"))?;
    // Typed by the generated Alf types: a result the metamodel does not
    // allow is refused here, not printed.
    let namespace: qed_model::alf::Namespace = serde_json::from_value(out)
        .map_err(|e| format!("{TRANSFORMATION}: the result is not an Alf namespace: {e}"))?;
    let text = std::fs::read_to_string(GRAMMAR).map_err(|e| format!("{GRAMMAR}: {e}"))?;
    let grammar = qed_model::grammar::printing::parse_ebnf("alf.print", &text)
        .map_err(|e| format!("{GRAMMAR}: {e}"))?;
    let alf = qed_model::grammar::unparse::print(
        &grammar,
        "namespace",
        &serde_json::to_value(&namespace)?,
    )
    .map_err(|e| format!("{GRAMMAR}: {e}"))?;
    print!("{alf}");
    Ok(())
}
