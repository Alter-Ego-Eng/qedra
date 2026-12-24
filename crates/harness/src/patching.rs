//! `qed diff`, `qed apply` (moves included) and `qed fix`.

use super::*;

/// `qed diff OLD (NEW | --patch PATCH) [--format markdown|term|json]
/// [--json] [--color auto|always|never]`.
pub(super) fn diff_command(old_file: &str, args: &[&str]) -> Result<()> {
    let (mut new_file, mut patch, mut format, mut color) = (None, None, "markdown", "auto");
    let (mut with_impact, mut profiles, mut because) = (false, Vec::new(), None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--patch" => patch = Some(*it.next().ok_or("--patch needs a file")?),
            "--impact" => with_impact = true,
            "--profile" => profiles.push(*it.next().ok_or("--profile needs a name")?),
            "--because" => because = Some(*it.next().ok_or("--because needs a text")?),
            "--json" => format = "json",
            "--format" => format = it.next().ok_or("--format needs a value")?,
            "--color" => color = it.next().ok_or("--color needs a value")?,
            f if f.starts_with("--") => return Err(format!("unknown option {f}").into()),
            f if new_file.is_none() => new_file = Some(f),
            f => return Err(format!("unexpected argument {f}").into()),
        }
    }
    let old = load_model(old_file)?;
    let old_text = std::fs::read_to_string(old_file)?;
    let new_text;
    let new = match (new_file, patch) {
        (Some(n), None) => {
            new_text = std::fs::read_to_string(n)?;
            load_model(n)?
        }
        (None, Some(p)) => {
            let model_text = std::fs::read_to_string(old_file)?;
            let patch_text = std::fs::read_to_string(p)?;
            let used = used_of(old_file)?;
            match tuml::apply_all_with(&model_text, &patch_text, &used) {
                Ok((m, _)) => {
                    new_text = tuml::splice_with(&model_text, Some(&patch_text), &m, &used)?;
                    m
                }
                Err(problems) => {
                    let r = report::Reading {
                        problems: &problems,
                        model: (old_file, &model_text),
                        patch: Some((p, &patch_text)),
                    };
                    print!("{}", r.text());
                    return Err(Rejected.into());
                }
            }
        }
        _ => return Err("give the new model, or --patch PATCH".into()),
    };
    let impact = if with_impact || !profiles.is_empty() {
        Some(impact::impact(&old, &new, &profiles)?)
    } else {
        None
    };
    // The rationale is the requester's, labelled as such: qed never writes it.
    let why = because.map(qed_review::rationale);
    // Declarations worded differently with the same meaning (step 29b).
    let reworded = tuml::reworded_with(&old_text, &new_text, &used_of(old_file)?);
    match format {
        "json" => {
            let items = qed_review::change_set(&old, &new)?;
            let hazards = qed_review::risk::hazards(&old, &new, &items)?;
            let out = serde_json::json!({
                "because": because,
                "changes": items.iter().map(qed_review::Item::to_json).collect::<Vec<_>>(),
                "hazards": hazards.iter().map(|h| serde_json::json!({
                    "category": h.category.words(),
                    "element": h.element,
                    "sentence": h.sentence,
                })).collect::<Vec<_>>(),
                "impact": impact.as_deref().map(impact::json),
                "reworded": reworded,
            });
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        "term" => {
            use std::io::IsTerminal;
            let paint = match color {
                "always" => true,
                "never" => false,
                _ => std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
            };
            let width = std::env::var("COLUMNS")
                .ok()
                .and_then(|c| c.parse().ok())
                .unwrap_or(100);
            print!("{}", why.unwrap_or_default());
            if !reworded.is_empty() {
                println!(
                    "Meaning unchanged (worded differently): {}",
                    reworded.join("; ")
                );
            }
            print!("{}", qed_review::term::review(&old, &new, paint, width)?);
            if let Some(i) = &impact {
                print!("\n{}", impact::markdown(i));
            }
        }
        "markdown" => {
            // The rationale and the impact go under the title.
            let mut extra = why.unwrap_or_default();
            if let Some(i) = &impact {
                extra += &impact::markdown(i);
                extra.push('\n');
            }
            let page = qed_review::with_rewordings(&qed_review::review(&old, &new)?, &reworded);
            println!("{}", qed_review::with_preface(&page, &extra));
        }
        other => {
            return Err(format!("unknown format {other:?}: use markdown, term or json").into());
        }
    }
    Ok(())
}

/// A patch that moves declarations to another model (step 32b): both models
/// are written, or neither, once each passes the gate.
pub(super) fn apply_move(
    model_file: &str,
    model_text: &str,
    mv: &tuml::moving::Move,
    flags: &Flags<'_>,
) -> Result<()> {
    use tuml::workspace::compose;
    let moved = tuml::moving::apply(std::path::Path::new(model_file), model_text, mv)
        .map_err(|e| format!("the move cannot be applied; {model_file} is unchanged: {e}"))?;
    let target_file = moved.target_file.display().to_string();
    let mut diagnostics = run_gate(&compose(&moved.source, &moved.source_used))?;
    diagnostics.extend(run_gate(&compose(&moved.target, &moved.target_used))?);
    if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        eprintln!("qed: the moved models do not pass the gate; nothing is written");
        let sources = Sources {
            model: None,
            patch: None,
            map: None,
        };
        return report(&diagnostics, &sources, flags.format);
    }
    if flags.review.is_some() {
        eprintln!("qed: a move changes no element: no review page");
    }
    if flags.dry_run {
        print!("{}\n{}", moved.source_text, moved.target_text);
    } else {
        std::fs::write(&target_file, &moved.target_text)?;
        std::fs::write(model_file, &moved.source_text)?;
    }
    eprintln!(
        "qed: moved {} to {} ({target_file}{}){}",
        mv.names.join(", "),
        mv.to,
        if moved.created { ", new" } else { "" },
        if flags.dry_run { " (dry run)" } else { "" }
    );
    Ok(())
}

pub(super) fn apply(model_file: &str, patch_file: &str, flags: Flags<'_>) -> Result<()> {
    let mut patch_text = std::fs::read_to_string(patch_file)?;
    // Whether the model was rewritten, and what was corrected (`qed.v1`).
    crate::contract::set("applied", serde_json::json!(false));
    crate::contract::set("corrections", serde_json::json!([]));
    let model_text = match std::fs::read_to_string(model_file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => new_model(model_file, &patch_text)?,
        Err(e) => return Err(e.into()),
    };
    if flags.fix {
        let (fixed, applied) = tuml::fix::auto_patch(&model_text, &patch_text);
        for f in &applied {
            let line = format!("qed: corrected the patch, line {}: {}", f.pos.line, f.title);
            // Told with the result too, so an agent sees it.
            match flags.format {
                Format::Text => eprintln!("{line}"),
                Format::Json => crate::contract::push(
                    "corrections",
                    serde_json::json!({
                        "title": f.title,
                        "line": f.pos.line,
                        "column": f.pos.column,
                    }),
                ),
                Format::Markdown => println!("{line}\n"),
            }
        }
        patch_text = fixed;
    }
    if let Ok(Some(mv)) = tuml::moving::of_patch(&patch_text) {
        return apply_move(model_file, &model_text, &mv, &flags);
    }
    let used = used_with_patch(model_file, &model_text, &patch_text)?;
    let (model, map) = match tuml::apply_all_with(&model_text, &patch_text, &used) {
        Ok(m) => m,
        Err(problems) => {
            eprintln!("qed: the patch cannot be applied; {model_file} is unchanged");
            let r = report::Reading {
                problems: &problems,
                model: (model_file, &model_text),
                patch: Some((patch_file, &patch_text)),
            };
            print!("{}", r.render(flags.format));
            return Err(Rejected.into());
        }
    };
    tuml::workspace::forward_declarations_hold(&model, &used)
        .map_err(|e| format!("{model_file}: {e}"))?;
    let diagnostics = run_gate(&tuml::workspace::compose(&model, &used))?;
    let sources = Sources {
        model: Some((model_file, &model_text)),
        patch: Some((patch_file, &patch_text)),
        map: Some(&map),
    };
    if diagnostics.iter().any(|d| d.severity == Severity::Error) {
        eprintln!("qed: the patched model does not pass the gate; {model_file} is unchanged");
        return report(&diagnostics, &sources, flags.format);
    }
    let text = tuml::splice_with(&model_text, Some(&patch_text), &model, &used)?;
    if let Some(page) = flags.review {
        let before =
            tuml::parse_with(&model_text, &used).map_err(|e| format!("{model_file}: {e}"))?;
        let page_text = qed_review::with_rewordings(
            &qed_review::review(&before, &model)?,
            &tuml::reworded_with(&model_text, &text, &used),
        );
        std::fs::write(page, format!("{page_text}\n"))?;
    }
    if flags.dry_run {
        // The model as the patch would leave it: in the result for JSON,
        // as text and as canonical IR (what `qed parse --format json`
        // gives as `model`).
        if flags.format == Format::Json {
            crate::contract::set("text", serde_json::json!(text));
            crate::contract::set(
                "model",
                serde_json::from_str(&qed_model::canonical::to_string(&model)?)?,
            );
        } else {
            print!("{text}");
        }
    } else {
        std::fs::write(model_file, text)?;
        crate::contract::set("applied", serde_json::json!(true));
        if flags.format == Format::Text {
            println!("qed: patch applied; the model passes the gate");
        }
    }
    if flags.format != Format::Text {
        report(&diagnostics, &sources, flags.format)?;
    }
    Ok(())
}

/// `qed fix MODEL [--patch PATCH] [--dry-run]`: apply the fixes that are the
/// only plausible ones (misspelled names with one nearest name of the right
/// kind), to the model or to the patch, then report what is left.
pub(super) fn fix(model_file: &str, args: &[&str]) -> Result<()> {
    let (mut patch_file, mut dry_run) = (None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--patch" => patch_file = Some(*it.next().ok_or("--patch needs a file")?),
            "--dry-run" => dry_run = true,
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    let model_text = std::fs::read_to_string(model_file)?;
    let (file, before, (after, applied)) = match patch_file {
        Some(p) => {
            let text = std::fs::read_to_string(p)?;
            let fixed = tuml::fix::auto_patch(&model_text, &text);
            (p, text, fixed)
        }
        None => (
            model_file,
            model_text.clone(),
            tuml::fix::auto_model(&model_text),
        ),
    };
    for f in &applied {
        eprintln!("qed: {file}:{}:{}: {}", f.pos.line, f.pos.column, f.title);
    }
    if dry_run {
        print!("{after}");
    } else if after != before {
        std::fs::write(file, &after)?;
    }
    eprintln!(
        "qed: {} applied{}",
        match applied.len() {
            1 => "1 fix".to_string(),
            n => format!("{n} fixes"),
        },
        if dry_run { " (dry run)" } else { "" }
    );
    let remaining = match patch_file {
        Some(_) => tuml::apply_all(&model_text, &after).err(),
        None => tuml::parse_all(&after).err(),
    };
    if let Some(problems) = remaining {
        let r = report::Reading {
            problems: &problems,
            model: (model_file, &model_text),
            patch: patch_file.map(|p| (p, after.as_str())),
        };
        print!("{}", r.text());
        return Err(Rejected.into());
    }
    Ok(())
}

/// The text a patch for a model file that does not exist starts from: the
/// empty model the patch names, at the patch's version. The file must be
/// named after the model (`Profile` in `profile.tuml`), so a mistyped path
/// never creates a model.
fn new_model(model_file: &str, patch_text: &str) -> Result<String> {
    let header = patch_text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let named = header
        .strip_prefix("Patch for ")
        .and_then(|rest| rest.split_once(", version "))
        .and_then(|(name, v)| {
            Some((
                name.trim(),
                v.trim().strip_suffix('.')?.parse::<i64>().ok()?,
            ))
        });
    let Some((name, version)) = named else {
        return Err(format!("{model_file} does not exist, and the patch does not start with `Patch for NAME, version N.`").into());
    };
    let expected = tuml::moving::file_name(name);
    let given = std::path::Path::new(model_file)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or_default();
    if given != expected {
        return Err(format!(
            "{model_file} does not exist; a patch for {name} creates {expected}, not {given}"
        )
        .into());
    }
    eprintln!("qed: {model_file} does not exist: the patch creates the model {name}");
    Ok(format!("Model {name}, version {version}.\n"))
}

/// The models a model uses once a patch is applied: a model the patch
/// creates uses nothing yet, and `Use House.` adds to what the model uses
/// before the patch is applied. `qed apply` and `qed change` read the same.
pub(crate) fn used_with_patch(
    model_file: &str,
    model_text: &str,
    patch_text: &str,
) -> Result<Vec<qed_model::ir::Model>> {
    let exists = std::path::Path::new(model_file).exists();
    let added = tuml::workspace::patch_uses(patch_text);
    if added.is_empty() {
        return if exists {
            used_of(model_file)
        } else {
            Ok(Vec::new())
        };
    }
    let mut names = if exists {
        tuml::workspace::uses_of(model_text)
    } else {
        Vec::new()
    };
    names.extend(added);
    let header = format!("Model Patched, version 1, uses {}.\n", names.join(" and "));
    Ok(tuml::workspace::used_models_of(
        std::path::Path::new(model_file),
        header,
    )?)
}
