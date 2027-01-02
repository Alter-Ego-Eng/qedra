//! The examples of a package's operations (step 65k) as tables: of an
//! operation somebody else provides, the model knows no more than these, so
//! the code that does it is tested with them, by hand.

use std::fmt::Write as _;

use qed_cartridge_api::CartridgeError;
use qed_cartridge_api::rust::snake;
use qed_model::ir::{Expr, UnaryOp};
use qed_model::tuml::names::words;

use crate::{Meta, unsupported};

impl Meta<'_> {
    /// One table for each operation: the values of each example, in the order
    /// of the parameters, and what it gives, or nothing when it refuses.
    pub(super) fn rust_examples(&self) -> Result<String, CartridgeError> {
        let mut s = String::new();
        for x in &self.model.examples {
            let mut ops = self.model.operations.iter();
            let Some(op) = ops.find(|o| Some(&o.id) == x.operation.as_ref()) else {
                return Err(unsupported(&x.id, "examples of a kind of text"));
            };
            let mut rows = String::new();
            let mut types: Vec<&str> = Vec::new();
            for e in &x.examples {
                let mut args = Vec::new();
                types.clear();
                for a in &e.args {
                    let [one] = a.items.as_slice() else {
                        return Err(unsupported(&x.id, "an example that gives a list"));
                    };
                    let (value, r#type) = literal(one, &x.id)?;
                    args.push(value);
                    types.push(r#type);
                }
                let answer = match &e.answer {
                    Some(v) => format!("Some({})", literal(v, &x.id)?.0),
                    None => "None".to_string(),
                };
                args.push(answer);
                for line in e.description.iter().flat_map(|d| d.lines()) {
                    let _ = writeln!(rows, "{}", format!("    // {line}").trim_end());
                }
                let _ = writeln!(rows, "    ({}),", args.join(", "));
            }
            let gives = x.examples.iter().find_map(|e| e.answer.as_ref());
            // All refuse: what it would give does not matter.
            let gives = gives.map_or(Ok("&str"), |v| literal(v, &x.id).map(|l| l.1))?;
            types.retain(|t| !t.is_empty());
            let _ = writeln!(
                s,
                "\n/// The examples of \"{}\": the values, and what it gives, or nothing when it refuses.",
                words(&op.name)
            );
            for line in x.description.iter().flat_map(|d| d.lines()) {
                let _ = writeln!(s, "{}", format!("/// {line}").trim_end());
            }
            types.push("");
            let _ = write!(
                s,
                "#[rustfmt::skip]\npub const EXAMPLES_OF_{}: &[({}Option<{gives}>)] = &[\n{rows}];\n",
                snake(&op.name).to_ascii_uppercase(),
                types.join(", ")
            );
        }
        Ok(s)
    }
}

/// A value as Rust, and its type.
fn literal(e: &Expr, id: &str) -> Result<(String, &'static str), CartridgeError> {
    Ok(match e {
        Expr::StringLit { value } => (format!("{value:?}"), "&str"),
        Expr::BoolLit { value } => (value.to_string(), "bool"),
        Expr::IntLit { value } => (value.to_string(), "i64"),
        Expr::Unary {
            op: UnaryOp::Neg,
            operand,
        } => {
            let (value, r#type) = literal(operand, id)?;
            (format!("-{value}"), r#type)
        }
        _ => {
            return Err(unsupported(
                id,
                "an example with a value other than a text, a whole number or a truth value",
            ));
        }
    })
}

#[cfg(test)]
mod tests {
    use crate::Meta;

    fn rust(text: &str) -> Result<String, String> {
        let model = qed_model::tuml::parse(text).unwrap();
        let meta = Meta::new(&model).unwrap();
        meta.rust_examples().map_err(|e| e.to_string())
    }

    /// The examples of an operation are a table of its values and of what it
    /// gives; what a table cannot hold is refused, never left out.
    #[test]
    fn examples_are_a_table() {
        let head = "Model M, version 1.\n\nOperation reading with sentence (text of at most 9 characters) and step (integer from negative 9 to 9) gives text of at most 9 characters or refuses.\n\nOperation mean with values (list of at most 3 integer from 0 to 9) gives integer from 0 to 9.\n\nA RunId is text written as 2 digits.\n\n";
        let told = rust(&format!(
            "{head}Examples of reading:\n> As people write.\n  - with \"a \\\"b\\\"\" as the sentence and negative 1 as the step, it gives \"c\"\n  - with \"d\" as the sentence and 2 as the step, it refuses\n    > No such letter.\n"
        ))
        .unwrap();
        assert_eq!(
            told,
            "\n/// The examples of \"reading\": the values, and what it gives, or nothing when it refuses.\n/// As people write.\n#[rustfmt::skip]\npub const EXAMPLES_OF_READING: &[(&str, i64, Option<&str>)] = &[\n    (\"a \\\"b\\\"\", -1, Some(\"c\")),\n    // No such letter.\n    (\"d\", 2, None),\n];\n"
        );
        for (examples, why) in [
            (
                "Examples of mean:\n  - with 1 and 2 as the values, it gives 1\n",
                "an example that gives a list",
            ),
            (
                "Examples of a RunId:\n  - \"01\" is one\n",
                "examples of a kind of text",
            ),
        ] {
            let told = rust(&format!("{head}{examples}")).unwrap_err();
            assert!(told.contains(why), "{told}");
        }
        assert_eq!(rust(head).unwrap(), "");
    }
}
