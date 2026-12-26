//! What the commands give `qed_core`: the Lean gate found on this machine,
//! the lexicon, and the programs of command cartridges; and how a result is
//! shown on the command line.

use std::sync::OnceLock;

use qed_core::gate::ProcessGate;
use qed_core::{Error, Found, Tools};
use qed_model::lexicon::Lexicon;

use super::*;

/// The lexicon of step 37, read once: qed's own, with the word table when
/// it is installed.
pub(crate) fn lexicon() -> &'static Lexicon {
    static LEXICON: OnceLock<Lexicon> = OnceLock::new();
    LEXICON.get_or_init(Lexicon::load)
}

/// The gate `$QED_CHECK` names, the in-tree build, the one next to qed, or
/// the one on `PATH`.
pub(crate) fn gate() -> &'static ProcessGate {
    static GATE: OnceLock<ProcessGate> = OnceLock::new();
    GATE.get_or_init(ProcessGate::find)
}

pub(crate) fn tools() -> Tools<'static> {
    Tools {
        gate: Some(gate()),
        lexicon: lexicon(),
        // QED_HINTS=generic keeps the Lean gate's own hints (for benchmarks).
        generic_hints: std::env::var("QED_HINTS").as_deref() == Ok("generic"),
        programs: Some(&command::Commands),
    }
}

/// Print what was found; `Rejected` if it holds an error.
pub(crate) fn show(found: &Found, format: Format, run: &Run) -> Result<()> {
    print!("{}", found.render(format, run, lexicon()));
    if found.no_error() {
        Ok(())
    } else {
        Err(Rejected.into())
    }
}

/// A result, or its error; with JSON, a refusal of the texts is an object of
/// the contract too, printed here.
pub(crate) fn or_refused<T>(
    command: &str,
    file: &str,
    format: Format,
    result: qed_core::Result<T>,
) -> Result<T> {
    if format == Format::Json
        && let Err(Error::Refused { problems, .. }) = &result
    {
        print!(
            "{}",
            Run::new(command, file).render(problems.clone().into())
        );
    }
    Ok(result?)
}

/// Print diagnostics; `Rejected` if any is an error.
pub(crate) fn report(
    diagnostics: &[Diagnostic],
    sources: &Sources<'_>,
    format: Format,
) -> Result<()> {
    let found = Found::located(diagnostics.to_vec(), qed_core::Asked::Answered, sources);
    show(&found, format, &Run::default())
}

/// The Lean gate's diagnostics of a model.
pub(crate) fn run_gate(model: &Model) -> Result<Vec<Diagnostic>> {
    Ok(tools().model(model)?.unwrap_or_default())
}

/// The gate's diagnostics about a JSON text.
pub(crate) fn run_checker(question: Question, json: &str) -> Result<Vec<Diagnostic>> {
    Ok(tools().ask(question, json)?.unwrap_or_default())
}

/// The models a model file uses, with what they use (step 32a).
pub(crate) fn used_of(file: &str) -> Result<Vec<Model>> {
    Ok(Workspace::on_disk().used(file, &std::fs::read_to_string(file)?)?)
}
