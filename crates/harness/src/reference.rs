//! Commands that print or check reference material: the words of the language,
//! the catalogue of rules, views, contexts, grammars and schemas.

use super::*;

/// `qed language [--format json|textmate|editor] [--check]`: the words of
/// the language and their roles (computed from the grammar), the editor
/// support generated from them, or the Lean language gate's verdict.
pub(super) fn language(args: &[&str]) -> Result<()> {
    let mut format = "json";
    let mut check = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--format" => format = it.next().ok_or("--format needs a value")?,
            "--check" => check = true,
            other => return Err(format!("unexpected argument {other:?}").into()),
        }
    }
    let language = qed_model::grammar::language();
    if check {
        let diagnostics = run_checker(&["--language"], &canonical::to_string(&language)?)?;
        return report(&diagnostics, &Sources::default(), Format::Text);
    }
    match format {
        "json" => print!("{}", canonical::to_string(&language)?),
        "textmate" => print!("{}", qed_model::grammar::textmate(&language)),
        "editor" => print!("{}", qed_model::grammar::editor_settings(&language)),
        other => {
            return Err(format!("unknown format {other:?}: use json, textmate or editor").into());
        }
    }
    Ok(())
}

/// `qed rules`: the catalogue of rules (`model/self/diagnostics.tuml`), as
/// text, JSON or Markdown; `--docs FILE [--check]` rewrites (or checks) the
/// tables of a document between `<!-- qed rules LIST -->` markers.
pub(super) fn rules(args: &[&str]) -> Result<()> {
    let (mut format, mut docs, mut check) = ("text", None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--format" => format = it.next().ok_or("--format needs a value")?,
            "--docs" => docs = Some(*it.next().ok_or("--docs needs a file")?),
            "--check" => check = true,
            other => return Err(format!("unexpected argument {other:?}").into()),
        }
    }
    use qed_model::rules;
    if let Some(file) = docs {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        let updated = rules::update_docs(&text).map_err(|e| format!("{file}: {e}"))?;
        if check {
            if updated != text {
                return Err(format!(
                    "{file}: the tables of rules differ from model/self/diagnostics.tuml; run `qed rules --docs {file}`"
                )
                .into());
            }
        } else if updated != text {
            std::fs::write(file, updated).map_err(|e| format!("{file}: {e}"))?;
            eprintln!("qed: rewrote the tables of rules in {file}");
        }
        return Ok(());
    }
    let all = rules::all();
    match format {
        "text" => {
            for e in &all {
                let kind = if e.warning { "warning" } else { "error" };
                println!(
                    "{:<18} {kind:<7} {}: {}",
                    e.code, e.element, e.specification
                );
            }
        }
        "json" => {
            let rows: Vec<_> = all
                .iter()
                .map(|e| {
                    serde_json::json!({
                        "list": e.list, "rule": e.code, "element": e.element,
                        "severity": if e.warning { "Warning" } else { "Error" },
                        "specification": e.specification,
                    })
                })
                .collect();
            println!("{}", serde_json::to_string_pretty(&rows)?);
        }
        "markdown" => {
            let mut lists: Vec<&str> = all.iter().map(|e| e.list).collect();
            lists.dedup();
            for list in lists {
                println!("### {list}\n\n{}", rules::markdown(list));
            }
        }
        other => {
            return Err(format!("unknown format {other:?}: use text, json or markdown").into());
        }
    }
    Ok(())
}

/// Run the Lean target gate on a target model.
pub(super) fn run_target_gate(target: &qed_model::target::Target) -> Result<Vec<Diagnostic>> {
    run_checker(&["--target"], &canonical::to_string(target)?)
}

pub(super) fn run_checker(args: &[&str], json: &str) -> Result<Vec<Diagnostic>> {
    run_checker_as(args, json)
}

/// The Lean checker's output on `json`, read as `T`.
pub(super) fn run_checker_as<T: serde::de::DeserializeOwned>(
    args: &[&str],
    json: &str,
) -> Result<T> {
    let ir = std::env::temp_dir().join(format!("qed-check-{}.json", std::process::id()));
    std::fs::write(&ir, json)?;
    let gate = gate_command();
    // `--known`: a gate that has the option refuses what it does not know of
    // the model; an older one, which would pass over it, refuses the option.
    let output = std::process::Command::new(&gate)
        .arg("--known") // the gate's option (run_checker), not one of qed's
        .args(args)
        .arg(&ir)
        .output();
    let _ = std::fs::remove_file(&ir);
    let output = output.map_err(|e| format!("cannot run the Lean gate {}: {e}", gate.display()))?;
    if output.status.code() == Some(2) {
        let said = String::from_utf8_lossy(&output.stderr);
        if said.starts_with("usage:") {
            return Err(format!(
                "the Lean gate {} is older than this qed and would not check all of the model: build both from the same version (`cd lean && lake build`), or name the new one in QED_CHECK",
                gate.display()
            )
            .into());
        }
        return Err(format!("the Lean gate failed: {said}").into());
    }
    let stdout = String::from_utf8(output.stdout)?;
    Ok(serde_json::from_str(&stdout)?)
}

/// The bounded view of a model for a fixed-size target, as JSON: what a
/// cartridge for that target generates from (`model/self/bounded.tuml`).
pub(super) fn view(file: &str, target: &str, procedures: bool, transformed: bool) -> Result<()> {
    let t = qed_cartridge_api::targets::by_name(target).ok_or_else(|| {
        format!("unknown target {target:?}: use c, rust, systemverilog, wit or lean")
    })?;
    let model = qed_model::lowering::lower(&load_model(file)?);
    if procedures {
        let p = if transformed {
            qed_cartridge_api::procedure::transformed(&model, t)
        } else {
            qed_cartridge_api::procedure::procedures(&model, t)
        }
        .map_err(|e| format!("{file}: {e}"))?;
        print!("{}", canonical::to_string(&p)?);
        return Ok(());
    }
    let v = qed_cartridge_api::bounded::view(&model, t).map_err(|e| format!("{file}: {e}"))?;
    print!("{}", canonical::to_string(&v)?);
    Ok(())
}

pub(super) fn context(file: &str, level: &str) -> Result<()> {
    let detail = match level {
        "structure" => tuml::Detail::Structure,
        "summary" => tuml::Detail::Summary,
        "full" => tuml::Detail::Full,
        other => {
            return Err(
                format!("unknown detail level {other:?}: use structure, summary or full").into(),
            );
        }
    };
    print!("{}", tuml::print_with(&load_model(file)?, detail)?);
    Ok(())
}

pub(super) fn grammar(start: &str, flags: &[&str]) -> Result<()> {
    use qed_model::grammar::{self, Start};
    if start.ends_with(".ebnf") {
        return grammar_file(start, flags);
    }
    let start = match start {
        "model" => Start::Model,
        "patch" => Start::Patch,
        "target" => Start::Target,
        "transformation" => Start::Transformation,
        other => {
            return Err(format!(
                "unknown start symbol {other:?}: use model, patch, target or transformation"
            )
            .into());
        }
    };
    let (mut format, mut vocabulary, mut check) = ("ebnf", None, false);
    let mut certificates = None;
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        if *flag == "--check" {
            check = true;
            continue;
        }
        match (*flag, rest.next()) {
            ("--format", Some(f)) => format = f,
            ("--vocabulary", Some(file)) => vocabulary = Some(load_model(file)?),
            ("--certificates", Some(dir)) => certificates = Some(*dir),
            _ => return Err(format!("unexpected argument {flag:?}").into()),
        }
    }
    let rules = grammar::rules(start, vocabulary.as_ref());
    let name = format!("{start:?}").to_lowercase();
    if let Some(dir) = certificates {
        return write_certificates(
            &grammar::bnf(&grammar::printing::from_rules(&name, &rules)),
            dir,
        );
    }
    if check {
        let checked = check_grammar(&grammar::bnf(&grammar::printing::from_rules(&name, &rules)));
        let joined = check_modules(start, vocabulary.as_ref());
        return checked.and(joined);
    }
    let text = match format {
        "ebnf" => grammar::ebnf(&rules),
        "gbnf" => grammar::gbnf(&rules),
        "lark" => grammar::lark(&rules),
        "bnf" => {
            canonical::to_string(&grammar::bnf(&grammar::printing::from_rules(&name, &rules)))?
        }
        other => {
            return Err(format!("unknown format {other:?}: use ebnf, gbnf, lark or bnf").into());
        }
    };
    print!("{text}");
    Ok(())
}

/// The modules of one of qed's grammars and where they are joined (step
/// 57): a reference to another module's rule that the module does not name
/// among its uses is an error.
fn check_modules(
    start: qed_model::grammar::Start,
    vocabulary: Option<&qed_model::ir::Model>,
) -> Result<()> {
    use qed_model::grammar::modules;
    let all = modules::modules(start, vocabulary);
    let joins: usize = all.iter().map(|m| modules::joined(m).len()).sum();
    println!(
        "modules: {} ({}), joined at {joins} rules",
        all.len(),
        all.iter()
            .map(|m| format!("{} {}", m.name, m.rules.len()))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let errors = modules::joins(&all);
    for e in &errors {
        println!("error: {e}");
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err("the grammar's modules are not joined where they say".into())
    }
}

/// `qed grammar FILE.ebnf [--format ebnf|bnf] [--check]`: a grammar written
/// in EBNF (a printing grammar, step 54a), read into the printing form and
/// written back canonically, in plain BNF, or checked like qed's own.
fn grammar_file(file: &str, flags: &[&str]) -> Result<()> {
    use qed_model::grammar::{bnf, printing};
    let (mut format, mut check, mut metamodel) = ("ebnf", false, None);
    let mut certificates = None;
    let mut rest = flags.iter();
    while let Some(flag) = rest.next() {
        match *flag {
            "--check" => check = true,
            "--certificates" => {
                certificates = Some(*rest.next().ok_or("--certificates needs a directory")?)
            }
            "--format" => format = rest.next().ok_or("--format needs a value")?,
            "--metamodel" => metamodel = Some(*rest.next().ok_or("--metamodel needs a model")?),
            _ => return Err(format!("unexpected argument {flag:?}").into()),
        }
    }
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let name = std::path::Path::new(file)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("grammar");
    let g = printing::parse_ebnf(name, &text).map_err(|e| format!("{file}: {e}"))?;
    if let Some(dir) = certificates {
        return write_certificates(&bnf(&g), dir);
    }
    if check {
        if let Some(file) = metamodel {
            // The mapping of a printing grammar to its metamodel (step 54b).
            let m = load_model(file)?;
            let findings = qed_model::grammar::mapping::check(&g, &m);
            for f in &findings {
                let level = if f.error { "error" } else { "warning" };
                println!("{level}: {}: {}", f.rule, f.message);
            }
            if findings.iter().any(|f| f.error) {
                return Err(format!("the mapping to {} has errors", m.name).into());
            }
        }
        return check_grammar(&bnf(&g));
    }
    match format {
        "ebnf" => print!("{}", printing::to_ebnf(&g)),
        "bnf" => print!("{}", canonical::to_string(&bnf(&g))?),
        other => return Err(format!("unknown format {other:?}: use ebnf or bnf").into()),
    }
    Ok(())
}

/// `qed grammar NAME --certificates DIR`: the Englib certificates of the
/// grammar in plain BNF, for `englib-check` to prove (step 54f):
/// `NAME.cfg-useful.json` (every production used), and `NAME.cfg-ll1.json`
/// (unambiguous) when every choice is decided by the next word, else
/// `NAME.cfg-lr1.json` when its LALR(1) automaton has no conflict.
fn write_certificates(g: &qed_model::grammars::BnfGrammar, dir: &str) -> Result<()> {
    use qed_model::grammar::{analyse, certificates};
    std::fs::create_dir_all(dir)?;
    let write = |kind: &str, v: &serde_json::Value| -> Result<()> {
        let path = std::path::Path::new(dir).join(format!("{}.{kind}.json", g.name));
        std::fs::write(&path, format!("{}\n", serde_json::to_string_pretty(v)?))?;
        println!("wrote {}", path.display());
        Ok(())
    };
    let useful = certificates::useful(g).ok_or_else(|| {
        format!(
            "grammar {}: a rule derives no text or is not reached",
            g.name
        )
    })?;
    write("cfg-useful", &useful)?;
    let analysis = analyse(g);
    match certificates::ll1(g, &analysis) {
        Some(c) => write("cfg-ll1", &c)?,
        None => println!(
            "grammar {}: not LL(1) ({} choices the next word does not decide): no cfg-ll1 certificate",
            g.name,
            analysis.conflicts.len()
        ),
    }
    // Not LL(1): an LALR(1) automaton without conflicts still proves it
    // unambiguous, of the grammar rewritten so that one word decides
    // (`grammar::push`, the same language).
    if !analysis.conflicts.is_empty() {
        let rewritten = if qed_model::grammar::lookahead::checked(&g.name) {
            qed_model::grammar::push::pushed(g)
        } else {
            g.clone()
        };
        if rewritten.productions.len() != g.productions.len() {
            println!(
                "grammar {}: rewritten with the words that follow rules: {} productions",
                g.name,
                rewritten.productions.len()
            );
        }
        let g = &rewritten;
        let analysis = analyse(g);
        let m = qed_model::grammar::lr1::automaton(g, &analysis);
        match qed_model::grammar::lr1::certificate(g, &analysis, &m) {
            Some(c) => write("cfg-lr1", &c)?,
            None => {
                println!(
                    "grammar {}: not LALR(1) ({} conflicts in {} states): no cfg-lr1 certificate",
                    g.name,
                    m.conflicts.len(),
                    m.states.len()
                );
                let mut seen = std::collections::BTreeSet::new();
                for c in &m.conflicts {
                    if seen.insert((c.lookahead.clone(), c.actions.clone())) {
                        println!("  on {}: {}", c.lookahead, c.actions.join(", "));
                        // The items that ask for each action, the dot where
                        // the reading stands.
                        for (&(p, dot), la) in &m.states[c.state].items {
                            let rhs = &g.productions[p].rhs;
                            let wants = match rhs.get(dot) {
                                Some(x) => *x == c.lookahead,
                                None => la.contains(&c.lookahead),
                            };
                            if wants {
                                let mut words: Vec<&str> = rhs.iter().map(String::as_str).collect();
                                words.insert(dot, "\u{b7}");
                                println!("      {} = {}", g.productions[p].lhs, words.join(" "));
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// `qed grammar KIND --check`: the Lean grammar gate on the grammar in
/// plain BNF (every symbol defined, every rule reachable), then what qed
/// computes: rules that derive no text (an error) and the rules whose
/// choice the next word does not decide: for a grammar qed reads text with,
/// an error unless `model/grammar/lookahead.tuml` lists it with its reason
/// (step 54f; Englib certifies the rest).
fn check_grammar(g: &qed_model::grammars::BnfGrammar) -> Result<()> {
    let diagnostics = run_checker(&["--grammar"], &canonical::to_string(g)?)?;
    let analysis = qed_model::grammar::analyse(g);
    let rules: std::collections::BTreeSet<&str> =
        g.productions.iter().map(|p| p.lhs.as_str()).collect();
    println!(
        "grammar {}: {} rules, {} productions, {} terminals",
        g.name,
        rules.len(),
        g.productions.len(),
        g.terminals.len()
    );
    for r in &analysis.useless {
        println!("error: {r} derives no text");
    }
    use qed_model::grammar::lookahead;
    // A grammar whose values may end where they could go on (the
    // catalogue's suffixes) is refined so that each text has one
    // derivation: its LR(1) automaton, not the next word alone, shows it.
    if !lookahead::suffixes(&g.name).is_empty() {
        let m = qed_model::grammar::lr1::automaton(g, &analysis);
        if m.conflicts.is_empty() {
            println!(
                "LR(1): its LALR(1) automaton ({} states) has no conflict: every text has one derivation",
                m.states.len()
            );
        } else {
            for c in &m.conflicts {
                println!(
                    "error: state {}, on {}: {}",
                    c.state,
                    c.lookahead,
                    c.actions.join(", ")
                );
            }
        }
        if !analysis.useless.is_empty() || !m.conflicts.is_empty() {
            report(&diagnostics, &Sources::default(), Format::Text)?;
            return Err("the grammar has rules that derive no text or LR(1) conflicts".into());
        }
        return report(&diagnostics, &Sources::default(), Format::Text);
    }
    if analysis.conflicts.is_empty() {
        println!("LL(1): every choice is decided by the next word");
    } else {
        println!(
            "LL(1): the next word does not decide the choice in {} rule{}:",
            analysis.conflicts.len(),
            if analysis.conflicts.len() == 1 {
                ""
            } else {
                "s"
            }
        );
        for (r, words) in &analysis.conflicts {
            let words: Vec<&str> = words.iter().map(String::as_str).collect();
            println!("  {r}: {}", words.join(" "));
        }
    }
    // Not LL(1): the grammar rewritten so that one word decides, which
    // keeps its language, is checked by its LALR(1) automaton. Without
    // conflict, every text has one derivation. Only for the grammars qed
    // reads text with: printing grammars are large, and the rewriting tries
    // each conflict.
    let mut lr1_conflicts = false;
    if !analysis.conflicts.is_empty() && lookahead::checked(&g.name) {
        let rewritten = qed_model::grammar::push::pushed(g);
        let m = qed_model::grammar::lr1::automaton(
            &rewritten,
            &qed_model::grammar::analyse(&rewritten),
        );
        if m.conflicts.is_empty() {
            println!(
                "LR(1): rewritten with the words that follow rules ({} productions), its LALR(1) automaton ({} states) has no conflict: every text has one derivation",
                rewritten.productions.len(),
                m.states.len()
            );
        } else {
            println!(
                "LR(1): {} conflicts in the LALR(1) automaton of the rewritten grammar ({} states)",
                m.conflicts.len(),
                m.states.len(),
            );
            for c in &m.conflicts {
                println!(
                    "error: state {}, on {}: {}",
                    c.state,
                    c.lookahead,
                    c.actions.join(", ")
                );
            }
            lr1_conflicts = true;
        }
    }
    // A grammar qed reads text with: every choice the next word does not
    // decide is listed, with its reason, in `model/grammar/lookahead.tuml`.
    let mut unlisted = false;
    if lookahead::checked(&g.name) {
        let c = lookahead::compare(&g.name, analysis.conflicts.keys());
        for r in &c.unlisted {
            println!(
                "error: {r}: the next word does not decide this choice, and model/grammar/lookahead.tuml does not say why: make the alternatives begin with different words, or list the rule with its reason"
            );
        }
        for r in &c.stale {
            println!(
                "error: {r}: listed in model/grammar/lookahead.tuml, but the next word now decides it: remove it from the list"
            );
        }
        unlisted = !c.unlisted.is_empty() || !c.stale.is_empty();
        if !unlisted && !analysis.conflicts.is_empty() {
            println!(
                "LL(1): each of these is listed with its reason in model/grammar/lookahead.tuml"
            );
        }
    }
    if !analysis.useless.is_empty() {
        report(&diagnostics, &Sources::default(), Format::Text)?;
        return Err("the grammar has rules that derive no text".into());
    }
    if unlisted {
        report(&diagnostics, &Sources::default(), Format::Text)?;
        return Err(
            "the grammar's choices differ from those listed in model/grammar/lookahead.tuml".into(),
        );
    }
    if lr1_conflicts {
        report(&diagnostics, &Sources::default(), Format::Text)?;
        return Err("the grammar is not shown unambiguous: LR(1) conflicts".into());
    }
    report(&diagnostics, &Sources::default(), Format::Text)
}

/// `qed schema --dir DIR [--check]`: every published schema, the IR in one
/// file per package (step 32c).
pub(super) fn schema_dir(dir: &str, check: bool) -> Result<()> {
    let mut stale = Vec::new();
    for (path, text) in canonical::schema_files()? {
        let path = std::path::Path::new(dir).join(path);
        if check {
            if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
                stale.push(path.display().to_string());
            }
        } else {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&path, text)?;
            println!("wrote {}", path.display());
        }
    }
    if stale.is_empty() {
        Ok(())
    } else {
        Err(format!("stale, run qed schema --dir {dir}: {}", stale.join(", ")).into())
    }
}
