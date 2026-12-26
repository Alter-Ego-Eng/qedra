//! `qed diff`, `qed apply` (moves included) and `qed fix`.

use qed_core::{Workspace, applying, several};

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
                        lexicon: lexicon(),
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

pub(super) fn apply(model_file: &str, patch_file: &str, flags: Flags<'_>) -> Result<()> {
    let patch_text = std::fs::read_to_string(patch_file)?;
    let options = applying::Options {
        fix: flags.fix,
        review: flags.review.is_some(),
        base: match flags.base {
            Some(file) => Some(std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?),
            None => None,
        },
    };
    let mut notes = applying::Notes::default();
    let result = applying::apply(
        &Workspace::on_disk(),
        model_file,
        (patch_file, &patch_text),
        options,
        &tools(),
        &mut notes,
    );
    if let Some(name) = &notes.creates {
        eprintln!("qed: {model_file} does not exist: the patch creates the model {name}");
    }
    for c in &notes.corrections {
        let line = format!("qed: corrected the patch, line {}: {}", c.line, c.title);
        // Told with the result too, so an agent sees it.
        match flags.format {
            Format::Text => eprintln!("{line}"),
            Format::Json => {}
            Format::Markdown => println!("{line}\n"),
        }
    }
    let mut applied = or_refused("apply", model_file, flags.format, result)?;
    if flags.record {
        match &applied.patch {
            Some(recorded) => std::fs::write(patch_file, recorded)?,
            None => {
                eprintln!("qed: {patch_file} does not read, or moves declarations: not recorded")
            }
        }
    }
    if !applied.found.no_error() {
        if !applied.conflicts.is_empty() {
            eprintln!(
                "qed: {model_file} has changed since the patch was written, where the patch changes it; it is unchanged"
            );
            show(&applied.found, flags.format, &applied.run).ok();
            if flags.format != Format::Json {
                print!(
                    "{}",
                    qed_core::conflicts::sides(
                        &applied.conflicts,
                        flags.format,
                        qed_core::conflicts::Of::Patch
                    )
                );
            }
            return Err(Rejected.into());
        }
        if !applied.found.unread.is_empty() {
            eprintln!("qed: the patch cannot be applied; {model_file} is unchanged");
        } else if applied.moved.is_some() {
            eprintln!("qed: the moved models do not pass the gate; nothing is written");
        } else {
            eprintln!("qed: the patched model does not pass the gate; {model_file} is unchanged");
        }
        return show(&applied.found, flags.format, &applied.run);
    }
    if let (Some(file), Some(page)) = (flags.review, &applied.page) {
        std::fs::write(file, page)?;
    }
    if !flags.dry_run {
        // The model a move leaves is written last, once the other is.
        for (file, text) in applied.texts.iter().rev() {
            std::fs::write(file, text)?;
        }
        applied.run.set("applied", serde_json::json!(true));
        for key in ["text", "texts", "model", "patch"] {
            applied.run.extra.remove(key);
        }
    }
    // What others have changed since the patch was written is kept.
    if let Some(notes) = applied.run.extra.get("notes") {
        eprintln!(
            "qed: {model_file} has changed since the patch was written: both changes are kept"
        );
        for n in notes.as_array().into_iter().flatten() {
            eprintln!("qed: {}", n.as_str().unwrap_or_default());
        }
    }
    if let Some(moved) = &applied.moved {
        if flags.review.is_some() {
            eprintln!("qed: a move changes no element: no review page");
        }
        if flags.dry_run && flags.format != Format::Json {
            print!("{}\n{}", applied.texts[0].1, applied.texts[1].1);
        }
        eprintln!(
            "qed: moved {} to {} ({}{}){}",
            moved.names.join(", "),
            moved.to,
            moved.file,
            if moved.created { ", new" } else { "" },
            if flags.dry_run { " (dry run)" } else { "" }
        );
        if flags.format == Format::Json {
            return show(&applied.found, flags.format, &applied.run);
        }
        return Ok(());
    }
    if flags.dry_run && flags.format != Format::Json {
        print!("{}", applied.texts[0].1);
    } else if flags.format == Format::Text {
        use qed_model::rules::MergeRule;
        let unrecorded = MergeRule::MUnrecorded.code();
        let surprising = MergeRule::MSurprising.code();
        for d in &applied.found.diagnostics {
            if d.rule == unrecorded || d.rule == surprising {
                eprintln!("qed: warning[{}] {}: {}", d.rule, d.element, d.message);
            }
        }
        println!("qed: patch applied; the model passes the gate");
    }
    if flags.format != Format::Text {
        show(&applied.found, flags.format, &applied.run)?;
    }
    Ok(())
}

/// `qed apply MODEL PATCH PATCH...` (step 61c): every patch that holds with
/// those before it; the others are told, and hold nothing up.
pub(super) fn apply_several(model_file: &str, files: &[&str], flags: &Flags<'_>) -> Result<()> {
    if flags.base.is_some() || !flags.profiles.is_empty() {
        return Err("--base is of one patch: record in each what it was written against".into());
    }
    let mut patches = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        patches.push(((*f).to_string(), text));
    }
    let ws = Workspace::on_disk();
    let before = std::fs::read_to_string(model_file)?;
    if flags.record {
        for (f, text) in &mut patches {
            *text = applying::record(&ws, model_file, &before, text)?;
            std::fs::write(&*f, &*text)?;
        }
    }
    let result = several::apply_several(&ws, model_file, &patches, flags.fix, &tools());
    let mut done = or_refused("apply", model_file, flags.format, result)?;
    let written = !flags.dry_run && !done.applied.is_empty() && done.found.no_error();
    if written {
        std::fs::write(model_file, &done.text)?;
    } else if done.found.no_error() {
        done.run.set("text", serde_json::json!(done.text));
    }
    done.run.set("applied", serde_json::json!(written));
    if let (Some(page), Some(model)) = (flags.review, &done.model) {
        let old = tuml::parse_with(&before, &ws.used(model_file, &before)?)?;
        std::fs::write(page, format!("{}\n", qed_review::review(&old, model)?))?;
    }
    if flags.format == Format::Json {
        print!("{}", done.found.render(Format::Json, &done.run, lexicon()));
    } else {
        if flags.dry_run {
            print!("{}", done.text);
        }
        for i in &done.applied {
            eprintln!("qed: {}: applied", files[*i]);
        }
        for h in &done.held {
            let with: Vec<&str> = h.with.iter().map(|i| files[*i]).collect();
            let with = match with.as_slice() {
                [] => "on its own".to_string(),
                all => format!("with {}", all.join(" and ")),
            };
            eprintln!(
                "qed: {}: not applied; it does not hold {with}:",
                files[h.patch]
            );
            let of = qed_core::conflicts::Of::Merge;
            eprint!("{}", h.found.render(flags.format, &done.run, lexicon()));
            eprint!(
                "{}",
                qed_core::conflicts::sides(&h.conflicts, flags.format, of)
            );
        }
    }
    if done.held.is_empty() && done.found.no_error() {
        Ok(())
    } else {
        Err(Rejected.into())
    }
}

/// `qed rebase MODEL PATCH [--base FILE] [--out PATCH]`: the patch written
/// for the model of today, or why it cannot be.
pub(super) fn rebase(model_file: &str, patch_file: &str, args: &[&str]) -> Result<()> {
    let (mut base, mut out) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--base" => {
                base = Some(std::fs::read_to_string(
                    it.next().ok_or("--base needs a file")?,
                )?)
            }
            "--out" => out = Some(*it.next().ok_or("--out needs a file")?),
            other => return Err(format!("unexpected argument {other}").into()),
        }
    }
    let text = std::fs::read_to_string(patch_file)?;
    if base.is_none() && !tuml::original::is_recorded(&text) {
        return Err(format!(
            "{patch_file} does not say what it was written against: give that model with --base"
        )
        .into());
    }
    let ws = Workspace::on_disk();
    match several::rebase(&ws, model_file, (patch_file, &text), base, &tools())? {
        Ok(done) => {
            for n in &done.notes {
                eprintln!("qed: {n}");
            }
            if !done.kept {
                eprintln!("qed: written anew: what the patch still changes in {model_file}");
            }
            match out {
                Some(f) => std::fs::write(f, done.patch)?,
                None => print!("{}", done.patch),
            }
            Ok(())
        }
        Err(refused) => {
            eprintln!("qed: {patch_file} does not hold on {model_file} as it is now");
            print!("{}", refused.render(Format::Text, &tools()));
            Err(Rejected.into())
        }
    }
}

/// The text a patch gives to a model as its author had read it: what they
/// know the model to be once it is applied. `None` when it does not apply.
pub(crate) fn after(model_file: &str, read: &str, patch: &str) -> Option<String> {
    let (patch, _) = tuml::fix::auto_patch(read, patch);
    let used = used_with_patch(model_file, read, &patch).ok()?;
    let (model, _) = tuml::apply_all_with(read, &patch, &used).ok()?;
    tuml::splice_with(read, Some(&patch), &model, &used).ok()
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
            lexicon: lexicon(),
        };
        print!("{}", r.text());
        return Err(Rejected.into());
    }
    Ok(())
}

/// The models a model uses once a patch is applied, as `qed apply` reads
/// them.
pub(crate) fn used_with_patch(
    model_file: &str,
    model_text: &str,
    patch_text: &str,
) -> Result<Vec<Model>> {
    Ok(applying::used_with_patch(
        &Workspace::on_disk(),
        model_file,
        model_text,
        patch_text,
    )?)
}
