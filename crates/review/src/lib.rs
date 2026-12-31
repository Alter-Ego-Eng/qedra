//! Review projections of a model, for people: Mermaid diagrams, a Markdown
//! documentation page, and review pages that show what a change does.
//!
//! Everything here is a deterministic function of the IR. The projections are
//! read-only: they never feed back into the model.

pub mod callers;
pub mod changes;
mod data;
pub mod diff;
mod differences;
mod evidence;
pub mod mermaid;
mod nesting;
#[cfg(test)]
mod oracle;
pub mod page;
mod platform;
pub mod risk;
mod stated;
pub mod stored;
mod telling;
pub mod term;

pub use changes::{Comparison, Item, Kind, badge, change_set, compare};
pub use data::{data, written};
pub use diff::{Change, ChangeKind, diff};
pub use differences::differences;
pub use evidence::{Evidence, evidence};
pub use page::{concerned, document, review, review_of};
pub use platform::platform;

/// A review page with `extra` (the rationale, the impact) under its title.
pub fn with_preface(page: &str, extra: &str) -> String {
    if extra.is_empty() {
        return page.to_string();
    }
    let (head, rest) = page.split_once("\n\n").unwrap_or((page, ""));
    let (title, rest) = rest.split_once("\n\n").unwrap_or((rest, ""));
    format!("{head}\n\n{title}\n\n{extra}{rest}")
}

/// The rationale as the requester gave it, labelled: qed never writes it.
pub fn rationale(because: &str) -> String {
    format!("Why (as requested): {}\n\n", because.trim())
}

/// A review page with the declarations worded differently but meaning the
/// same (`qed_model::tuml::reworded`) named under the title, so a reviewer
/// knows they need no second look (step 29b).
pub fn with_rewordings(page: &str, reworded: &[String]) -> String {
    if reworded.is_empty() {
        return page.to_string();
    }
    let list: Vec<String> = reworded.iter().map(|r| format!("- `{r}`")).collect();
    let note = format!(
        "**Meaning unchanged** (worded differently):\n\n{}\n\n",
        list.join("\n")
    );
    let page = page.replacen("No changes.\n", "No change of meaning.\n", 1);
    // Right under the title (`# Review of …`).
    let at = page
        .find("# Review of ")
        .and_then(|t| page[t..].find("\n\n").map(|k| t + k + 2))
        .unwrap_or(page.len());
    format!("{}{note}{}", &page[..at], &page[at..])
}

#[cfg(test)]
mod tests {
    #[test]
    fn rewordings_go_under_the_title() {
        let page = "<!-- x -->\n\n# Review of T, version 1\n\nNo changes.\n";
        assert_eq!(
            super::with_rewordings(page, &["A Pump has:".to_string()]),
            "<!-- x -->\n\n# Review of T, version 1\n\n**Meaning unchanged** (worded differently):\n\n- `A Pump has:`\n\nNo change of meaning.\n"
        );
        assert_eq!(super::with_rewordings(page, &[]), page);
    }
}
