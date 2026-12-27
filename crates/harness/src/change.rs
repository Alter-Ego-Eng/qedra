//! `qed change`: the change loop. A source proposes a whole patch for the
//! requested change; qed parses it against the grammar, applies it to the
//! model and runs the Lean gate. A refused patch is answered with every
//! problem at once (the Markdown report, with the offending lines quoted), and
//! the source tries again on the same, unchanged model, up to a number of
//! rounds. The model file is written only when a patch passes.
//!
//! Before anything is reported, qed corrects what has only one plausible
//! correction (a misspelled name with one nearest name of the right kind):
//! the corrected patch is the one checked, and the corrections are recorded
//! and told to the source, so it does not spend a round on them.
//!
//! A source may also answer that the change cannot be done (step 63b, `This
//! cannot be done, because:`): an answer, not an error. The run ends there,
//! the model is unchanged, and the exit status is [`crate::REFUSED`].
//!
//! A patch that passes, and that the project's policy lets nobody make alone,
//! ends the run too (step 63d): what it needs is told, the patch is printed,
//! and the exit status is [`crate::owners::AWAITING`].
//!
//! The transcript (`--transcript FILE`) records each round: the patch, the
//! outcome, the rules broken, the feedback, and the tokens an LLM used. Replayed
//! from recorded patches (`--patches`), it is deterministic, and golden tests
//! compare it byte for byte.

use qed_adapters::{CommandSource, FileSource, PatchSource, Request, Usage};
use qed_model::grammar::{self, Start};
use qed_model::ir::{Diagnostic, Severity};
use qed_model::patches::Refusal;
use qed_model::process::{Change, Progress};
use qed_model::tuml;
use serde::Serialize;

use crate::{Refused, Rejected, Result, profile_diagnostics, run_gate};
use qed_core::applying;
use qed_core::found::Found;
use qed_core::report::{self, Sources};

#[derive(Default)]
struct Options<'a> {
    change: Option<String>,
    patches: Vec<&'a str>,
    command: Option<&'a str>,
    claude: bool,
    llm_model: Option<&'a str>,
    effort: Option<&'a str>,
    rounds: u32,
    transcript: Option<&'a str>,
    review: Option<&'a str>,
    dry_run: bool,
    /// Profiles whose lowering and generators must accept the result too.
    profiles: Vec<&'a str>,
}

fn options<'a>(args: &[&'a str]) -> Result<Options<'a>> {
    let mut o = Options {
        rounds: 3,
        ..Options::default()
    };
    let mut it = args.iter().copied().peekable();
    let value = |next: Option<&'a str>, flag: &str| -> Result<&'a str> {
        next.ok_or_else(|| format!("{flag} needs a value").into())
    };
    while let Some(flag) = it.next() {
        match flag {
            "--request" => o.change = Some(value(it.next(), flag)?.to_string()),
            "--request-file" => o.change = Some(std::fs::read_to_string(value(it.next(), flag)?)?),
            "--patches" => {
                while let Some(p) = it.next_if(|a| !a.starts_with("--")) {
                    o.patches.push(p);
                }
            }
            "--command" => o.command = Some(value(it.next(), flag)?),
            "--claude" => o.claude = true,
            "--llm-model" => o.llm_model = Some(value(it.next(), flag)?),
            "--effort" => o.effort = Some(value(it.next(), flag)?),
            "--rounds" => {
                o.rounds = value(it.next(), flag)?
                    .parse()
                    .ok()
                    .filter(|n| (1..=20).contains(n))
                    .ok_or("--rounds needs a number from 1 to 20 (the limit of model/self/process.tuml)")?;
            }
            "--transcript" => o.transcript = Some(value(it.next(), flag)?),
            "--review" => o.review = Some(value(it.next(), flag)?),
            "--dry-run" => o.dry_run = true,
            "--profile" => o.profiles.push(value(it.next(), flag)?),
            other => {
                return Err(format!(
                    "unexpected argument {other:?}\n{}",
                    crate::commands::usage()
                )
                .into());
            }
        }
    }
    let sources = usize::from(!o.patches.is_empty())
        + usize::from(o.command.is_some())
        + usize::from(o.claude);
    if sources != 1 {
        return Err(format!(
            "give exactly one source: --patches, --command or --claude\n{}",
            crate::commands::usage()
        )
        .into());
    }
    if o.change.is_none() {
        return Err(format!(
            "give the change: --request or --request-file\n{}",
            crate::commands::usage()
        )
        .into());
    }
    Ok(o)
}

fn source(o: &Options<'_>) -> Result<(Box<dyn PatchSource>, String)> {
    if !o.patches.is_empty() {
        return Ok((
            Box::new(FileSource::new(o.patches.clone())),
            "patches".into(),
        ));
    }
    if let Some(c) = o.command {
        return Ok((Box::new(CommandSource::new(c)), "command".into()));
    }
    claude(o)
}

#[cfg(feature = "claude")]
fn claude(o: &Options<'_>) -> Result<(Box<dyn PatchSource>, String)> {
    let s = qed_adapters::ClaudeSource::from_env(o.llm_model, o.effort)?;
    let name = format!(
        "claude:{}",
        o.llm_model.unwrap_or(qed_adapters::claude::DEFAULT_MODEL)
    );
    Ok((Box::new(s), name))
}

#[cfg(not(feature = "claude"))]
fn claude(_: &Options<'_>) -> Result<(Box<dyn PatchSource>, String)> {
    Err("this qed was built without the `claude` feature".into())
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    /// The patch passed the grammar and the gate, and was applied.
    Accepted,
    /// The patch does not follow the grammar, or does not apply to the model.
    Invalid,
    /// The patched model does not pass the gate.
    Rejected,
    /// The source says that the change cannot be done.
    Refused,
    /// The patch passed, and the project's policy asks for approvals.
    Awaiting,
}

#[derive(Serialize)]
struct Round {
    round: u32,
    patch: String,
    outcome: Outcome,
    /// The gate rules broken (errors only), in the gate's order.
    rules: Vec<String>,
    /// What the source was told (empty when accepted).
    feedback: String,
    /// Corrections qed made to the patch before checking it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    corrected: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    usage: Option<Usage>,
}

#[derive(Serialize)]
struct Transcript<'a> {
    model: &'a str,
    change: &'a str,
    source: &'a str,
    accepted: bool,
    /// Why the source says that it cannot be done, when it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    refusal: Option<&'a Refusal>,
    /// What the policy still asks for, when the patch passes and waits.
    #[serde(skip_serializing_if = "Option::is_none")]
    decision: Option<serde_json::Value>,
    rounds: Vec<Round>,
}

/// Run the change loop.
pub fn run(model_file: &str, args: &[&str]) -> Result<()> {
    let o = options(args)?;
    let change = o.change.as_deref().unwrap_or_default().trim().to_string();
    let model_text = std::fs::read_to_string(model_file)?;
    let used = crate::used_of(model_file)?;
    let before = tuml::parse_with(&model_text, &used).map_err(|e| format!("{model_file}: {e}"))?;
    let grammar_text = grammar::ebnf(&grammar::rules(Start::Patch, Some(&before)));
    let schema = grammar::json_schema(Some(&before));
    let (mut src, source_name) = source(&o)?;

    let mut rounds = Vec::new();
    let mut feedback: Option<String> = None;
    let mut accepted = None;
    let mut refused = None;
    // What the policy of the project says of the patch that passes.
    let mut judged = None;
    // The loop is the state machine of `model/self/process.tuml`, generated:
    // each step fires its event, and the round limit is the model's guard.
    let mut run = Change {
        limit: i64::from(o.rounds),
        ..Change::initial()
    };
    loop {
        if run.exhaust() {
            break;
        }
        let round = u32::try_from(run.round + 1).expect("the round is within 1 to 20");
        let request = Request {
            round,
            change: &change,
            model: &model_text,
            grammar: &grammar_text,
            schema: &schema,
            feedback: feedback.as_deref(),
        };
        let Some(proposal) = src.propose(&request)? else {
            eprintln!("qed: round {round}: the source has no more patches");
            run.run_out();
            break;
        };
        assert!(run.propose(), "a round within the limit");
        let patch_name = format!("patch, round {round}");
        // A patch written as JSON is one in words from here on; what is
        // told of it says where in the JSON.
        let (written, wrong) = match tuml::patch_json::read(&proposal.patch) {
            Ok(w) => (w, None),
            Err(e) => {
                let raw = tuml::patch_json::Written {
                    text: proposal.patch.clone(),
                    places: None,
                };
                (raw, Some(vec![e]))
            }
        };
        // An answer that says no is no patch: nothing in it is corrected.
        let answer = tuml::reply::refusal_of(&written.text, &before, &used);
        if let Some(Ok(r)) = answer {
            eprintln!("qed: round {round}: the source says that this cannot be done");
            tell_usage(round, proposal.usage.as_ref());
            rounds.push(Round {
                round,
                patch: written.text,
                outcome: Outcome::Refused,
                rules: Vec::new(),
                feedback: String::new(),
                corrected: Vec::new(),
                usage: proposal.usage,
            });
            assert!(run.refuse(), "a proposal is being checked");
            refused = Some(r);
            break;
        }
        let places = written.places.as_ref();
        // One that does not read, or names what the model does not have.
        let misread = wrong.or(answer.and_then(std::result::Result::err));
        let (patch, fixes) = match misread {
            Some(_) => (written.text.clone(), Vec::new()),
            None => tuml::fix::auto_patch(&model_text, &written.text),
        };
        let corrected: Vec<String> = fixes
            .iter()
            .map(|f| match places.map(|p| p.at(f.pos.line, f.pos.column)) {
                Some((pointer, line, _)) => format!("{pointer}, line {line}: {}", f.title),
                None => format!("line {}: {}", f.pos.line, f.title),
            })
            .collect();
        for c in &corrected {
            eprintln!("qed: round {round}: corrected {c}");
        }
        // How many errors the grammar and the gates report: the event the
        // loop's state machine takes (`check with errors`).
        // `Use House.` in the patch adds to what the model uses, as in
        // `qed apply`.
        let used = crate::patching::used_with_patch(model_file, &model_text, &patch)?;
        let (outcome, rules, fb, model, count) =
            match misread.map_or_else(|| tuml::apply_all_with(&model_text, &patch, &used), Err) {
                Err(problems) => {
                    let r = report::Reading {
                        problems: &problems,
                        model: (model_file, &model_text),
                        patch: Some((&patch_name, &patch)),
                        places,
                        lexicon: crate::lexicon(),
                    };
                    let fb = r.feedback();
                    (
                        Outcome::Invalid,
                        Vec::new(),
                        fb,
                        None,
                        problems.len().max(1),
                    )
                }
                Ok((model, map)) => {
                    let mut diagnostics = run_gate(&tuml::workspace::compose(&model, &used))?;
                    for p in &o.profiles {
                        diagnostics.extend(profile_diagnostics(&model, &used, p)?);
                    }
                    let errors: Vec<&Diagnostic> = diagnostics
                        .iter()
                        .filter(|d| d.severity == Severity::Error)
                        .collect();
                    if errors.is_empty() {
                        // A grammar is not a permission (step 63d).
                        let text = tuml::splice_with(&model_text, Some(&patch), &model, &used)?;
                        judged = crate::owners::judge(&[(model_file.to_string(), text)], None)?;
                        let outcome = match judged.as_ref().is_none_or(|j| j.accepted()) {
                            true => Outcome::Accepted,
                            false => Outcome::Awaiting,
                        };
                        (outcome, Vec::new(), String::new(), Some(model), 0)
                    } else {
                        let sources = Sources {
                            model: Some((model_file, &model_text)),
                            patch: Some((&patch_name, &patch)),
                            map: Some(&map),
                        };
                        let rules: Vec<String> = errors.iter().map(|d| d.rule.clone()).collect();
                        let asked = qed_core::Asked::Answered;
                        let mut found = Found::located(diagnostics, asked, &sources);
                        if let Some(places) = places {
                            found.place_in(&patch_name, places);
                        }
                        let fb = report::markdown(&found.diagnostics, &found.locations);
                        let count = rules.len();
                        (Outcome::Rejected, rules, fb, None, count)
                    }
                }
            };
        match &outcome {
            Outcome::Accepted => eprintln!("qed: round {round}: the patch passes the gate"),
            Outcome::Awaiting => {
                eprintln!("qed: round {round}: the patch passes the gate, and awaits approval");
            }
            Outcome::Invalid => eprintln!("qed: round {round}: invalid patch: {}", fb.trim()),
            Outcome::Rejected => eprintln!(
                "qed: round {round}: the gate refuses the patch: {}",
                rules.join(", ")
            ),
            Outcome::Refused => unreachable!("a refusal has ended the run"),
        }
        tell_usage(round, proposal.usage.as_ref());
        // The source learns what qed corrected, with the rest.
        let fb = if corrected.is_empty() || fb.is_empty() {
            fb
        } else {
            format!(
                "qed corrected: {}. Keep these corrections.\n\n{fb}",
                corrected.join("; ")
            )
        };
        rounds.push(Round {
            round,
            patch: written.text,
            outcome,
            rules,
            feedback: fb.clone(),
            corrected,
            usage: proposal.usage,
        });
        // The state machine decides: accepted exactly when there is no error.
        let count = i64::try_from(count.min(10_000)).expect("at most 10000");
        let lacks = judged.as_ref().map_or(0, qed_core::owning::Judged::lacks);
        let lacks = i64::try_from(lacks.min(10_000)).expect("at most 10000");
        assert!(run.check(count, lacks), "a proposal is being checked");
        if let (Progress::Accepted | Progress::Awaiting, Some(m)) = (&run.progress, model) {
            accepted = Some((m, patch));
            break;
        }
        feedback = Some(fb);
    }
    debug_assert!(matches!(
        run.progress,
        Progress::Accepted | Progress::Refused | Progress::Abandoned | Progress::Awaiting
    ));

    let waits = judged.filter(|_| run.progress == Progress::Awaiting);
    if let Some(path) = o.transcript {
        let t = Transcript {
            model: model_file,
            change: &change,
            source: &source_name,
            accepted: run.progress == Progress::Accepted,
            refusal: refused.as_ref(),
            decision: waits.as_ref().map(|j| j.json()).transpose()?,
            rounds,
        };
        std::fs::write(path, format!("{}\n", serde_json::to_string_pretty(&t)?))?;
    }
    if let Some(r) = refused {
        eprintln!("qed: {model_file} is unchanged");
        print!(
            "{}",
            tuml::reply::print(&r).ok_or("the refusal is not printed")?
        );
        return Err(Refused.into());
    }
    let Some((model, patch)) = accepted else {
        eprintln!("qed: no patch passed; {model_file} is unchanged");
        return Err(Rejected.into());
    };
    let used = crate::patching::used_with_patch(model_file, &model_text, &patch)?;
    let text = tuml::splice_with(&model_text, Some(&patch), &model, &used)?;
    if let Some(page) = o.review {
        // The request is the rationale, labelled as the requester's.
        let page_text = qed_review::with_preface(
            &qed_review::with_rewordings(
                &qed_review::review(&before, &model)?,
                &tuml::reworded_with(&model_text, &text, &used),
            ),
            &qed_review::rationale(&change),
        );
        std::fs::write(page, format!("{page_text}\n"))?;
    }
    if let Some(j) = &waits {
        for l in j.text().lines() {
            eprintln!("qed: policy: {l}");
        }
        let writes = j.policy.as_ref().is_some_and(|p| p.writes_unapproved());
        if o.dry_run || !writes {
            // The patch is what is proposed, for whoever approves it.
            eprintln!("qed: {model_file} is unchanged; the patch:");
            print!("{patch}");
            return Err(crate::owners::Unapproved.into());
        }
    }
    if o.dry_run {
        print!("{text}");
        return Ok(());
    }
    // Rounds take time: someone may have changed the model meanwhile. The
    // patch was written against the text read at the start (step 61a).
    if std::fs::read_to_string(model_file)? != model_text {
        return apply_since(model_file, &model_text, &patch);
    }
    std::fs::write(model_file, text)?;
    eprintln!("qed: {model_file} changed; it passes the gate");
    match waits {
        // Written as the project says, and still to be approved.
        Some(_) => Err(crate::owners::Unapproved.into()),
        None => Ok(()),
    }
}

/// The tokens a proposal took, when its source reports them.
fn tell_usage(round: u32, usage: Option<&Usage>) {
    let Some(u) = usage else { return };
    eprintln!(
        "qed: round {round}: tokens: {} in ({} cached, {} written to cache), {} out",
        u.input_tokens + u.cache_read_input_tokens + u.cache_creation_input_tokens,
        u.cache_read_input_tokens,
        u.cache_creation_input_tokens,
        u.output_tokens
    );
}

/// Apply an accepted patch to a model that has changed since `read`, the
/// text it was written against: only when it undoes nothing.
fn apply_since(model_file: &str, read: &str, patch: &str) -> Result<()> {
    let options = applying::Options {
        base: Some(read.to_string()),
        ..applying::Options::default()
    };
    let applied = applying::apply(
        &qed_core::Workspace::on_disk(),
        model_file,
        ("the accepted patch", patch),
        options,
        &crate::tools(),
        &mut applying::Notes::default(),
    )?;
    if !applied.found.no_error() {
        eprintln!(
            "qed: {model_file} has changed since the first round, and the patch does not hold on it; it is unchanged"
        );
        print!("{}", applied.render(report::Format::Text, &crate::tools()));
        return Err(Rejected.into());
    }
    std::fs::write(model_file, &applied.texts[0].1)?;
    eprintln!(
        "qed: {model_file} changed, with what others have changed since the first round; it passes the gate"
    );
    Ok(())
}
