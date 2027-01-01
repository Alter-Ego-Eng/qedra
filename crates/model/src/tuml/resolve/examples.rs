//! Examples (step 65k): what an operation gives for some values, or which
//! texts are of a kind. The resolver names what is written; the gate checks
//! the values, and that the examples come true (catalogue entries EX.*).

use super::*;
use crate::ir::{Example, ExampleSet, ExampleValue, Operation};
use crate::tuml::names::examples_id;
use crate::tuml::syntax::{ExampleDecl, ExamplesDecl, ExamplesOf};

impl Resolver {
    pub(super) fn examples(&self, model: &mut Model, doc: &Document) {
        for decl in &doc.decls {
            let Decl::Examples(x) = decl else {
                continue;
            };
            let Some(made) = self.example_set(model, x) else {
                continue;
            };
            if model.examples.iter().any(|o| o.id == made.id) {
                let why = format!("examples of {} are already declared", x.of.words());
                self.note(Error::at(x.of.pos(), why));
            } else {
                model.examples.push(made);
            }
        }
    }

    /// The examples of one element; every problem in them is noted.
    fn example_set(&self, model: &Model, x: &ExamplesDecl) -> Option<ExampleSet> {
        let before = self.errors.borrow().len();
        let of = format!("examples of {}", x.of.words());
        let checking = self.checking(model, &of, "check", &x.checking);
        let (operation, format) = match &x.of {
            ExamplesOf::Operation(name) => {
                (Some(self.ok(self.example_operation(model, name))?), None)
            }
            ExamplesOf::Format(kind) => {
                let Some(f) = model.formats.iter().find(|f| f.id == kind.text) else {
                    let why = format!("there is no kind of text {}", kind.text);
                    let all = model.formats.iter().map(|f| f.name.clone());
                    self.note(Error::at(kind.pos, why).about(kind.text.clone(), all));
                    return None;
                };
                (None, Some(f.id.clone()))
            }
        };
        let examples: Vec<Example> = x
            .examples
            .iter()
            .filter_map(|e| self.ok(self.example(operation, &x.of, e)))
            .collect();
        if self.errors.borrow().len() > before {
            return None;
        }
        Some(ExampleSet {
            id: examples_id(&x.of.id()),
            operation: operation.map(|o| o.id.clone()),
            format,
            checking,
            examples,
            description: x.description.clone(),
        })
    }

    fn example_operation<'m>(&self, model: &'m Model, name: &Name) -> Result<&'m Operation, Error> {
        let n = self.name(name)?;
        let written = name.words.join(" ");
        let named = |o: &&Operation| o.name == n;
        match model.operations.iter().find(named) {
            Some(o) if o.context.is_none() => Ok(o),
            Some(_) => Err(Error::at(
                name.pos,
                format!(
                    "\"{written}\" reads an object, which an example does not have: write a scenario of its class"
                ),
            )),
            None => {
                let all = model.operations.iter().map(|o| words(&o.name));
                let why = format!("there is no operation \"{written}\"");
                Err(Error::at(name.pos, why).about(written, all))
            }
        }
    }

    fn example(
        &self,
        operation: Option<&Operation>,
        of: &ExamplesOf,
        e: &ExampleDecl,
    ) -> Result<Example, Error> {
        let pos = e.text.as_ref().map(|t| t.1);
        let pos = pos.or(e.args.first().map(|a| a.0.pos)).unwrap_or(of.pos());
        let (Some(op), None) = (operation, &e.text) else {
            if operation.is_some() {
                let why = "an example of an operation says what it gives: \"with 3 as the n, it gives 1\"";
                return Err(Error::at(pos, why));
            }
            let Some((text, _)) = &e.text else {
                let why = "an example of a kind of text is a text: \"\"abc\" is one\" or \"\"abc\" is not one\"";
                return Err(Error::at(pos, why));
            };
            return Ok(Example {
                args: Vec::new(),
                text: Some(text.clone()),
                answer: None,
                refused: e.refused,
                description: e.description.clone(),
            });
        };
        let gives = e.gives.as_ref().map(|v| self.example_value(pos, v));
        Ok(Example {
            args: self.example_args(op, pos, e)?,
            text: None,
            answer: gives.transpose()?,
            refused: e.refused,
            description: e.description.clone(),
        })
    }

    /// A value for each parameter of the operation, in its order.
    fn example_args(
        &self,
        op: &Operation,
        pos: Pos,
        e: &ExampleDecl,
    ) -> Result<Vec<ExampleValue>, Error> {
        let said = words(&op.name);
        let mut args: Vec<ExampleValue> = Vec::new();
        for (name, values) in &e.args {
            let n = self.name(name)?;
            let written = name.words.join(" ");
            let Some(p) = op.params.iter().find(|p| p.name == n) else {
                let why = format!("\"{said}\" has no parameter \"{written}\"");
                let all = op.params.iter().map(|p| words(&p.name));
                return Err(Error::at(name.pos, why).about(written, all));
            };
            if args.iter().any(|a| a.name == n) {
                let why = format!("the {written} is given twice");
                return Err(Error::at(name.pos, why));
            }
            if values.len() > 1 && p.capacity.is_none() {
                let why = format!("the {written} is one value, not a list");
                return Err(Error::at(name.pos, why));
            }
            let items = values.iter().map(|v| self.example_value(name.pos, v));
            args.push(ExampleValue {
                name: n,
                items: items.collect::<Result<_, _>>()?,
            });
        }
        let place = |n: &str| op.params.iter().position(|p| p.name == n);
        args.sort_by_key(|a| place(&a.name));
        let missing = |p: &&crate::ir::Parameter| !args.iter().any(|a| a.name == p.name);
        if let Some(p) = op.params.iter().find(missing) {
            let p = words(&p.name);
            return Err(Error::at(
                pos,
                format!(
                    "the example gives no value to the {p} of \"{said}\": write \"with 1 as the {p}\""
                ),
            ));
        }
        Ok(args)
    }

    /// A value of an example: as it is, never computed.
    fn example_value(&self, pos: Pos, value: &syntax::Expr) -> Result<Expr, Error> {
        use syntax::Expr as S;
        let plain = match value {
            S::Number(..) | S::Bool(_) | S::Upper(_) | S::Text(_) => true,
            S::Negative(inner) => matches!(inner.as_ref(), S::Number(..)),
            _ => false,
        };
        if plain {
            return self.literal(value);
        }
        Err(Error::at(
            pos,
            "an example has values as they are: a number, a text in quotes, true, false or a value of an enumeration",
        ))
    }
}
