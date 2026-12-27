//! A plan in words (step 64a). The transformation
//! `model/transformations/plan-summary.tuml` chooses, groups, counts and
//! orders; the grammar `model/grammar/summary.print.ebnf` says it. Here they
//! are run, and nothing is worded.

use std::sync::LazyLock;

use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammar::unparse::{self, print};
use qed_model::grammars::PrintingGrammar;
use qed_model::metamodels;
use qed_model::plan::Plan;
use qed_model::transformation::Transformation;
use qed_model::tuml;

use crate::{Error, Result};

static TRANSFORMATION: LazyLock<Transformation> = LazyLock::new(|| {
    tuml::transformation::parse(include_str!(
        "../../../../model/transformations/plan-summary.tuml"
    ))
    .unwrap_or_else(|e| panic!("model/transformations/plan-summary.tuml: {e}"))
});

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "summary.print",
        include_str!("../../../../model/grammar/summary.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/summary.print.ebnf: {e}"))
});

/// What an entry of the transformation makes of a plan: an instance of
/// `model/self/summary.tuml`.
fn made(plan: &Plan, entry: Option<&str>) -> Result<serde_json::Value> {
    let input = serde_json::to_value(plan).map_err(|e| Error::Fault(e.to_string()))?;
    qed_transform::run_entry(
        &TRANSFORMATION,
        entry,
        &[metamodels::plan()],
        metamodels::summary(),
        &[input],
    )
    .map_err(|e| Error::Fault(format!("the summary of the plan: {e}")))
}

fn said(rule: &str, value: &serde_json::Value) -> Result<String> {
    print(&GRAMMAR, rule, value).map_err(|e| Error::Fault(format!("the summary of the plan: {e}")))
}

/// The statements of the summary, as data.
pub fn statements(plan: &Plan) -> Result<qed_model::summary::Summary> {
    serde_json::from_value(made(plan, None)?).map_err(|e| Error::Fault(e.to_string()))
}

/// The summary: a sentence a line.
pub fn text(plan: &Plan) -> Result<String> {
    said("summary", &made(plan, None)?)
}

/// The summary, then the lists.
pub fn report(plan: &Plan) -> Result<String> {
    let lists = made(plan, Some("lists"))?;
    Ok(text(plan)? + &said("lists", &lists)?)
}

/// The same in Markdown, for a pull request: the lists folded.
pub fn markdown(plan: &Plan) -> Result<String> {
    let summary = unparse::markdown(&text(plan)?);
    let lists = made(plan, Some("lists"))?;
    Ok(summary + "\n" + &said("markdown_lists", &lists)?)
}
