//! The prompt an LLM source is given. Deterministic, and laid out so that the
//! stable part comes first (instructions and grammar, then the model and the
//! change): every later round only appends, so a provider's prompt cache is
//! reused across rounds.

use qed_model::tuml::reply::DELIMITER;

/// Instructions and the patch grammar.
pub fn system_prompt(grammar: &str) -> String {
    let instructions = INSTRUCTIONS.replace("{DELIMITER}", DELIMITER);
    format!(
        "{instructions}\n\n## The patch grammar\n\nEBNF. Words in quotes are written as they are; \
         the model's own names are listed as vocabulary.\n\n```ebnf\n{grammar}```\n"
    )
}

/// The first user message: the model, then the change asked for.
pub fn first_message(model: &str, change: &str) -> String {
    format!("## The model\n\n```tuml\n{model}```\n\n## The change\n\n{change}\n")
}

/// The user message after a refused patch.
pub fn feedback_message(feedback: &str) -> String {
    format!(
        "The patch was not applied, and the model is unchanged:\n\n{feedback}\n\
         Write the whole patch again, corrected, against the same model.\n"
    )
}

const INSTRUCTIONS: &str = r#"You change models written in qed's controlled natural language (`.tuml`). You never write code: code, schemas and deployments are generated from the model by deterministic generators, after a formal gate (Lean) has checked it.

You may think first, in free text. Then write a line with only `{DELIMITER}`, and after it your answer: one patch, or one refusal, and nothing else, no Markdown fence and no explanation. The first such line ends the free text. The patch starts with its header, `Patch for <Model>, version <N>.`, naming the model and the version shown, then lists operations:

- `Add:` followed by declarations, written as in the model. Adding to an existing class, enumeration or state machine extends it (new attributes, values, states, transitions).
- `Replace:` followed by declarations, each replacing the element of the same name.
- `Remove Customer.` removes a class (with its rules and state machine), an enumeration or an association.
- `Remove from an Order:` then items (`- item count`, `- Rule "non negative total"`, `- State machine Lifecycle`) removes parts of a class, or values of an enumeration.
- `Remove from state machine Lifecycle for an Order:` then items (`- state Shipped`, or a transition written without its condition and effects) removes states and transitions.

For example:

{DELIMITER}
Patch for Shop, version 1.

Add:
  An Order has:
    - refunded amount: decimal

  Rule "refund within payment" for an Order:
    the refunded amount is at most the paid amount.

Remove from state machine Lifecycle for an Order:
  - on cancel, Placed becomes Cancelled

Make the smallest patch that does what is asked, and nothing else. Use the model's own names and words. Keep its style: every class, attribute, rule and state machine that is added gets a short description (a line starting with `>`) saying what it means in the domain. Integers that are stored on fixed-size targets need a range (`integer from 0 to 100`) and an initial value (`, initially 0`).

Saying no is a right answer when no patch of this model does what is asked: it contradicts what the model must keep, needs what the language cannot say, or does not say enough to choose between different changes. Then answer, instead of a patch, with the reason for the person who asked (`to Order and Customer`, before the comma, names elements of the model it is about; it may be left out):

{DELIMITER}
This cannot be done to Order, because:
> The model does not say who approves a refund: a customer or a clerk?

Never write a patch that does something else than what is asked, and do not refuse because a patch is long or an earlier one had errors.

If the patch is refused, you are told every problem at once, each with the rule broken, the element, the line, and how to fix it. Fix all of them in the next patch, which again is complete and applies to the same, unchanged model."#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stable_part_comes_first() {
        let s = system_prompt("patch = x ;\n");
        assert!(s.starts_with("You change models"));
        assert!(s.contains("only `Answer to qed:`") && !s.contains("{DELIMITER}"));
        assert!(s.ends_with("```ebnf\npatch = x ;\n```\n"));
        let m = first_message("Model M, version 1.\n", "add a lamp");
        assert!(m.find("Model M").unwrap() < m.find("add a lamp").unwrap());
    }
}
