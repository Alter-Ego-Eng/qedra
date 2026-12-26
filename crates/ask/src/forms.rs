//! The forms a question may have, from its printing grammar: each
//! alternative with a word in capitals where a part of the question goes.

use std::sync::LazyLock;

use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::{PrintingGrammar, Term};
use qed_model::naming::article;
use qed_model::tuml::names::words;

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "question.print",
        include_str!("../../../model/grammar/question.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/question.print.ebnf: {e}"))
});

static FORMS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let Some(start) = GRAMMAR.rules.first() else {
        return Vec::new();
    };
    let Term::Alternatives { options } = &start.body else {
        return Vec::new();
    };
    options
        .iter()
        .flat_map(written)
        .map(|w| w.join(" ").replace(" ?", "?"))
        .collect()
});

/// Every form of a question, in the order of the grammar: `Which rules read
/// the NAME of a CLASS?`.
pub fn forms() -> &'static [String] {
    &FORMS
}

/// The forms that share the most words with `text`, in its order: at most
/// three.
pub(crate) fn nearest(text: &str) -> Vec<String> {
    let asked: Vec<String> = split(text);
    let mut scored: Vec<(usize, usize, &String)> = forms()
        .iter()
        .enumerate()
        .map(|(i, f)| (common(&asked, &split(f)), i, f))
        .collect();
    scored.sort_by_key(|(n, i, _)| (std::cmp::Reverse(*n), *i));
    scored
        .iter()
        .take(3)
        .map(|(_, _, f)| (*f).clone())
        .collect()
}

fn split(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(64)
        .map(str::to_lowercase)
        .collect()
}

/// How many words two texts share, in one order.
fn common(a: &[String], b: &[String]) -> usize {
    let mut row = vec![0usize; b.len() + 1];
    for x in a {
        let mut before = 0;
        for (j, y) in b.iter().enumerate() {
            let here = row[j + 1];
            row[j + 1] = if x == y { before + 1 } else { here.max(row[j]) };
            before = here;
        }
    }
    row[b.len()]
}

/// The ways a term is written: a choice gives one each, an optional part is
/// written, a repetition is not.
fn written(t: &Term) -> Vec<Vec<String>> {
    match t {
        Term::Literal { text } => vec![vec![text.clone()]],
        Term::Assignment {
            attribute, term, ..
        } => match &**term {
            Term::Lexeme { class } if class == "ABSENT" => vec![Vec::new()],
            Term::Lexeme { class } => vec![vec![placeholder(attribute, class)]],
            t => written(t),
        },
        Term::RuleRef { rule } => GRAMMAR
            .rules
            .iter()
            .find(|r| &r.name == rule)
            .map_or_else(Vec::new, |r| written(&r.body)),
        Term::Sequence { items } => items.iter().fold(vec![Vec::new()], |all, i| {
            let ways = written(i);
            all.iter()
                .flat_map(|a| ways.iter().map(move |w| [a.clone(), w.clone()].concat()))
                .collect()
        }),
        Term::Alternatives { options } => options.iter().flat_map(written).collect(),
        Term::Optional { term } => written(term),
        _ => vec![Vec::new()],
    }
}

/// The word in capitals that stands for a part: `CLASS`, `a CLASS`,
/// `CONDITION`.
fn placeholder(attribute: &str, class: &str) -> String {
    let part = match attribute {
        "className" | "owner" | "subject" => "CLASS".to_string(),
        "instance" => "OBJECT".to_string(),
        a => words(a).to_uppercase(),
    };
    match class {
        "TUML_A_CLASS" => format!("{} {part}", article(&part.to_lowercase(), false)),
        "TUML_QUOTED" => format!("\"{part}\""),
        _ => part,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_forms_come_from_the_grammar() {
        let f = forms();
        for form in [
            "Which CLASS breaks a rule?",
            "Which CLASS is such that CONDITION?",
            "How many CLASS are there such that CONDITION?",
            "Is it true that every CLASS is such that CONDITION?",
            "Is it true of OBJECT that CONDITION?",
            "Which rules read the NAME of a CLASS?",
            "Where is the NAME of a CLASS used?",
            "What refuses the event NAME of a CLASS?",
            "Who may ACTION a CLASS?",
            "What may an ACTOR do?",
        ] {
            assert!(f.iter().any(|x| x == form), "{form} is not in {f:#?}");
        }
    }

    #[test]
    fn the_nearest_forms_share_the_words_asked() {
        assert_eq!(
            nearest("Which rules use the floor?")[0],
            "Which rules read the NAME of a CLASS?"
        );
    }
}
