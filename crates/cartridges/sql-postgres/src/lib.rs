//! The `sql-postgres` cartridge: the PostgreSQL schema of a platform-specific
//! model. Every decision (tables, types, keys, allowed values, comments) was
//! made by the lowering; this cartridge only spells it in SQL, by a
//! transformation and a printing grammar written in qed (step 54d).
//!
//! The ranges of numbers, the lower bounds and the formats of texts are
//! checked from the domain model's attributes ([`schema_of`]): comparisons
//! with the bounds (`ALL` of an array's values) for a range, a decimal's
//! bounds excluded or not, `char_length` for a minimum length,
//! `cardinality` for a minimum of values, and `~` with the format's pattern
//! anchored at both ends, written by `qed_cartridge_api::pattern` as every
//! target reads it.

use qed_model::ir::Sensitivity;
use std::sync::LazyLock;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammar::unparse::print;
use qed_model::grammars::PrintingGrammar;
use qed_model::ir::Model;
use qed_model::metamodels;
use qed_model::psm::Platform;
use qed_model::sql::{Check, Script};
use qed_model::transformation::Transformation;
use qed_model::tuml;

pub mod migration;

pub struct SqlPostgres;

impl Cartridge for SqlPostgres {
    fn id(&self) -> &'static str {
        "sql-postgres"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["local", "cloud"]
    }
    // The schema holds no value; a secret has a table of its own, which has a
    // column for its hash and none for itself.
    fn protects(&self) -> &'static [Sensitivity] {
        &[Sensitivity::Personal, Sensitivity::Secret]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        out.emit("schema.sql", schema_of(input.platform()?, input.model)?)
    }
}

/// A quoted SQL identifier: names such as `order` or `user` are reserved words.
pub fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

static TRANSFORMATION: LazyLock<Transformation> = LazyLock::new(|| {
    tuml::transformation::parse(include_str!("../../../../model/transformations/sql.tuml"))
        .unwrap_or_else(|e| panic!("model/transformations/sql.tuml: {e}"))
});

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "sql.print",
        include_str!("../../../../model/grammar/sql.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/sql.print.ebnf: {e}"))
});

/// The whole schema (step 54d): made from the platform model by the
/// transformation `model/transformations/sql.tuml` (tables, then foreign
/// keys and their indexes, so tables may refer to each other in any order,
/// then comments), typed by SQL's metamodel (`model/self/sql.tuml`) and
/// printed by the printing grammar `model/grammar/sql.print.ebnf`.
pub fn schema(p: &Platform) -> Result<String, CartridgeError> {
    let script = script(p)?;
    let fail = |e: String| CartridgeError::Transformation(format!("sql-postgres: {e}"));
    let value = serde_json::to_value(&script).map_err(|e| fail(e.to_string()))?;
    print(&GRAMMAR, "script", &value).map_err(fail)
}

/// The schema, with the checks of the lower bounds and the formats of the
/// model's attributes on the columns that store them.
pub fn schema_of(p: &Platform, model: &Model) -> Result<String, CartridgeError> {
    let script = script_of(p, model)?;
    let fail = |e: String| CartridgeError::Transformation(format!("sql-postgres: {e}"));
    let value = serde_json::to_value(&script).map_err(|e| fail(e.to_string()))?;
    print(&GRAMMAR, "script", &value).map_err(fail)
}

/// The schema as SQL's metamodel holds it, with every check.
fn script_of(p: &Platform, model: &Model) -> Result<Script, CartridgeError> {
    let mut script = script(p)?;
    bounds(&mut script, p, model)?;
    Ok(script)
}

/// The largest count PostgreSQL reads in a regular expression (`{n,m}`).
const MOST_COUNT: i64 = 255;

/// The checks of the fewest characters, the fewest values and the format
/// of each column that stores an attribute with them.
fn bounds(script: &mut Script, p: &Platform, model: &Model) -> Result<(), CartridgeError> {
    use qed_cartridge_api::pattern;
    let refuse = |element: &str, reason: String| CartridgeError::Unsupported {
        element: element.to_string(),
        reason,
    };
    for (table, made) in p.database.tables.iter().zip(script.tables.iter_mut()) {
        for (column, def) in table.columns.iter().zip(made.columns.iter_mut()) {
            let Some(a) = column.source.as_ref().and_then(|s| {
                model
                    .classes
                    .iter()
                    .flat_map(|c| c.attrs.iter())
                    .find(|a| &a.id == s)
            }) else {
                continue;
            };
            let array = column.max_elements.is_some();
            // The range of a number, a bound of a decimal excluded or not;
            // of each value of an array.
            if let Some(r) = &a.range {
                // A decimal's range may have one bound only (`CHECK
                // ("utilisation" >= 0)`).
                let (minimum, maximum) = (
                    r.has_min().then(|| r.number(r.min, None)),
                    r.has_max().then(|| r.number(r.max, None)),
                );
                let (minimum_excluded, maximum_excluded) = (r.min_excluded, r.max_excluded);
                let column = column.name.clone();
                def.checks.push(if array {
                    Check::ArrayRangeCheck {
                        column,
                        minimum,
                        maximum,
                        minimum_excluded,
                        maximum_excluded,
                    }
                } else {
                    Check::RangeCheck {
                        column,
                        minimum,
                        maximum,
                        minimum_excluded,
                        maximum_excluded,
                    }
                });
            }
            if array && a.multiplicity.lower > 0 {
                def.checks.push(Check::FewestCheck {
                    column: column.name.clone(),
                    minimum: a.multiplicity.lower,
                });
            }
            if array && (a.minimum_length.is_some() || a.format.is_some()) {
                return Err(refuse(
                    &a.id,
                    "a list of texts with a minimum length or a format: PostgreSQL checks each value of an array only through a function, which is not generated yet".into(),
                ));
            }
            if let Some(k) = a.minimum_length {
                def.checks.push(Check::LengthCheck {
                    column: column.name.clone(),
                    minimum: k,
                });
            }
            if let Some(id) = &a.format {
                let Some(f) = pattern::find(model, id) else {
                    return Err(refuse(
                        &a.id,
                        format!("the text format {id} is not in the model"),
                    ));
                };
                if pattern::largest_count(f.pattern) > MOST_COUNT {
                    return Err(refuse(
                        &f.kind.id,
                        format!(
                            "PostgreSQL counts repetitions up to {MOST_COUNT}: write a larger count as \"one or more\" with a maximum length"
                        ),
                    ));
                }
                def.checks.push(Check::PatternCheck {
                    column: column.name.clone(),
                    pattern: pattern::anchored(f.pattern),
                });
            }
        }
    }
    Ok(())
}

/// The schema as SQL's metamodel holds it, before it is printed.
fn script(p: &Platform) -> Result<Script, CartridgeError> {
    let fail = |e: String| CartridgeError::Transformation(format!("sql-postgres: {e}"));
    let input = serde_json::to_value(p).map_err(|e| fail(e.to_string()))?;
    let out = qed_transform::run(
        &TRANSFORMATION,
        &[metamodels::psm()],
        metamodels::sql(),
        &[input],
    )
    .map_err(fail)?;
    // A result SQL's metamodel does not allow is refused here, not printed.
    serde_json::from_value(out).map_err(|e| fail(e.to_string()))
}

/// What a condition's names are in SQL: a column of the selected table, a
/// numbered parameter, the stored text of an enumeration literal. `None`
/// when the name has no SQL counterpart.
pub trait SqlScope {
    fn column(&self, attr: &str) -> Option<String>;
    fn param(&self, name: &str) -> Option<usize>;
    fn literal(&self, id: &str) -> Option<String>;
    /// A value of an object reached through associations (`the blocked of
    /// the customer`, step 28d): a subquery that reads it by the foreign
    /// keys. `Err` with the reason when it cannot be read.
    fn linked(&self, object: &qed_model::ir::Expr, attr: &str) -> Result<String, String> {
        let _ = (object, attr);
        Err("a finder's condition reads values of the selected class".to_string())
    }
    /// The foreign key that stores an end of the selected class to one
    /// object (`"project"."team_id"`), which may be `NULL`.
    fn end(&self, end: &str) -> Option<String> {
        let _ = end;
        None
    }
}

/// A condition of a finder as a `WHERE` clause (step 24), fully
/// parenthesised. Columns are `NOT NULL`, so SQL's third truth value never
/// arises and the clause means what the condition means; the one nullable
/// column read, the foreign key of an end compared with an object given as
/// a parameter (`the team is equal to the wanted`), is tested for `NULL`
/// first, as OCL compares an absent end: equal to no object, different
/// from every one (`IS NOT NULL AND … = $1`, which an index on the key
/// still serves; `IS NULL OR … <> $1`). Lists and quantifiers have no
/// counterpart here: refused with the reason.
pub fn condition(e: &qed_model::ir::Expr, scope: &dyn SqlScope) -> Result<String, String> {
    use qed_model::ir::{BinaryOp as B, Expr as E, UnaryOp as U};
    let text = |s: &str| format!("'{}'", s.replace('\'', "''"));
    if let Some((end, param, equal)) = qed_cartridge_api::procedure::end_comparison(e) {
        let column = scope
            .end(end)
            .ok_or_else(|| format!("{end} is not a foreign key of the selected table"))?;
        let n = scope
            .param(param)
            .ok_or_else(|| format!("{param} is not a parameter"))?;
        return Ok(if equal {
            format!("({column} IS NOT NULL AND {column} = ${n})")
        } else {
            format!("({column} IS NULL OR {column} <> ${n})")
        });
    }
    Ok(match e {
        // Whether an end of the selected class has an object.
        E::Presence { value, present } if matches!(value.as_ref(), E::Linked { .. }) => {
            let E::Linked { end } = value.as_ref() else {
                unreachable!("matched")
            };
            let column = scope
                .end(end)
                .ok_or_else(|| format!("{end} is not a foreign key of the selected table"))?;
            let not = if *present { " NOT" } else { "" };
            format!("({column} IS{not} NULL)")
        }
        E::BoolLit { value } => if *value { "TRUE" } else { "FALSE" }.to_string(),
        E::IntLit { value } => value.to_string(),
        E::DecimalLit { value } => value.to_string(),
        E::StringLit { value } => text(value),
        E::EnumLit { literal } => text(
            &scope
                .literal(literal)
                .ok_or_else(|| format!("{literal} is not stored"))?,
        ),
        E::AttrRef { attr } => scope
            .column(attr)
            .ok_or_else(|| format!("{attr} is not a stored value of the selected class"))?,
        E::ParamRef { name } => format!(
            "${}",
            scope
                .param(name)
                .ok_or_else(|| format!("{name} is not a parameter"))?
        ),
        E::Unary { op, operand } => {
            let x = condition(operand, scope)?;
            match op {
                U::Not => format!("(NOT {x})"),
                U::Neg => format!("(-{x})"),
            }
        }
        // A formula (step 57): PostgreSQL has its functions. The quotient
        // is exact (`numeric`), not the integer division of two integers.
        E::Formula { body } => condition(body, scope)?,
        E::Binary {
            op: B::Div,
            lhs,
            rhs,
        } => format!(
            "({}::numeric / {})",
            condition(lhs, scope)?,
            condition(rhs, scope)?
        ),
        E::Binary {
            op: B::Pow,
            lhs,
            rhs,
        } => format!(
            "POWER({}, {})",
            condition(lhs, scope)?,
            condition(rhs, scope)?
        ),
        E::Apply {
            function,
            argument,
            others,
        } => {
            let args: Vec<&E> = std::iter::once(argument.as_ref()).chain(others).collect();
            use qed_model::ir::Function as F;
            let name = match function {
                F::Sqrt => "SQRT",
                F::Abs => "ABS",
                F::Min => "LEAST",
                F::Max => "GREATEST",
                F::Exp => "EXP",
                F::Ln => "LN",
                F::Sin => "SIN",
                F::Cos => "COS",
                F::Tan => "TAN",
                F::Floor => "FLOOR",
                F::Ceiling => "CEIL",
            };
            let args = args
                .iter()
                .map(|a| condition(a, scope))
                .collect::<Result<Vec<_>, _>>()?;
            format!("{name}({})", args.join(", "))
        }
        E::Binary { op, lhs, rhs } => {
            let sym = match op {
                B::Div | B::Pow => unreachable!("written above"),
                B::Add => "+",
                B::Sub => "-",
                B::Mul => "*",
                B::Eq => "=",
                B::Ne => "<>",
                // `timestamptz` and `date` order as times.
                B::Lt | B::Earlier => "<",
                B::Le => "<=",
                B::Gt | B::Later => ">",
                B::Ge => ">=",
                B::And => "AND",
                B::Or => "OR",
            };
            format!(
                "({} {sym} {})",
                condition(lhs, scope)?,
                condition(rhs, scope)?
            )
        }
        E::Convert { value, factor, .. } => format!("({} * {factor})", condition(value, scope)?),
        E::Length { text } => format!("char_length({})", condition(text, scope)?),
        E::Member { object, attr }
            if qed_cartridge_api::procedure::linked_path(object).is_some() =>
        {
            scope.linked(object, attr)?
        }
        E::Contains { text, part } => format!(
            "(strpos({}, {}) > 0)",
            condition(text, scope)?,
            condition(part, scope)?
        ),
        E::Count { .. }
        | E::Sum { .. }
        | E::Extreme { .. }
        | E::EndOf { .. }
        | E::Member { .. }
        | E::Presence { .. }
        | E::ElementsOf { .. }
        | E::Parts { .. }
        | E::Concat { .. }
        | E::Slice { .. }
        | E::Lowercase { .. }
        | E::Spell { .. }
        | E::Reachable { .. }
        | E::TextTest { .. }
        | E::KindTest { .. }
        | E::Distinct { .. }
        | E::AllDistinct { .. }
        | E::Consecutive { .. }
        | E::EachWord { .. }
        | E::OneOf { .. }
        | E::PowerOfTwo { .. }
        | E::Linked { .. }
        | E::LinkedFrom { .. }
        | E::LinkedCount { .. }
        | E::LinkedEach { .. }
        | E::LinkedSum { .. }
        | E::Exists { .. }
        | E::ForAll { .. } => {
            return Err(
                "a finder's condition reads single values: lists are not translated to SQL"
                    .to_string(),
            );
        }
        E::Before { .. } => return Err("a finder has no value from before".to_string()),
        E::Accumulate { .. } => {
            return Err("a sum over a list has no SQL form here".to_string());
        }
        E::Repeat { .. } => {
            return Err("a value computed in rounds has no SQL form here".to_string());
        }
        E::DerivedRef { derived } => return Err(format!("{derived}: not expanded")),
        E::Invoke { operation, .. } => {
            return Err(format!("the call of {operation}: not expanded"));
        }
        E::Choice {
            condition: c,
            chosen,
            other,
        } => format!(
            "(CASE WHEN {} THEN {} ELSE {} END)",
            condition(c, scope)?,
            condition(chosen, scope)?,
            condition(other, scope)?
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use qed_model::ir::{BinaryOp, Expr};

    struct S;
    impl SqlScope for S {
        fn column(&self, attr: &str) -> Option<String> {
            (attr == "Order.total").then(|| quote("total"))
        }
        fn param(&self, name: &str) -> Option<usize> {
            (name == "minimum").then_some(1)
        }
        fn literal(&self, id: &str) -> Option<String> {
            (id == "Currency.EUR").then(|| "EUR".to_string())
        }
        fn end(&self, end: &str) -> Option<String> {
            (end == "Places.customer").then(|| "\"order\".\"customer_id\"".to_string())
        }
    }

    fn bin(op: BinaryOp, lhs: Expr, rhs: Expr) -> Expr {
        Expr::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        }
    }

    #[test]
    fn conditions_become_parenthesised_where_clauses() {
        let total = Expr::AttrRef {
            attr: "Order.total".into(),
        };
        let e = bin(
            BinaryOp::And,
            bin(
                BinaryOp::Ge,
                total.clone(),
                Expr::ParamRef {
                    name: "minimum".into(),
                },
            ),
            bin(
                BinaryOp::Ne,
                Expr::StringLit {
                    value: "it's".into(),
                },
                Expr::EnumLit {
                    literal: "Currency.EUR".into(),
                },
            ),
        );
        assert_eq!(
            condition(&e, &S).unwrap(),
            "((\"total\" >= $1) AND ('it''s' <> 'EUR'))"
        );
        let e = Expr::Count {
            list: "Order.items".into(),
        };
        assert!(condition(&e, &S).unwrap_err().contains("lists"));
    }

    /// An end compared with an object given as a parameter: its foreign
    /// key, which may be `NULL`, compared as OCL compares an absent end.
    #[test]
    fn an_end_is_compared_by_its_key_without_null_answers() {
        let customer = || Expr::Linked {
            end: "Places.customer".into(),
        };
        let wanted = || Expr::ParamRef {
            name: "minimum".into(),
        };
        let key = "\"order\".\"customer_id\"";
        assert_eq!(
            condition(&bin(BinaryOp::Eq, customer(), wanted()), &S).unwrap(),
            format!("({key} IS NOT NULL AND {key} = $1)")
        );
        assert_eq!(
            condition(&bin(BinaryOp::Ne, wanted(), customer()), &S).unwrap(),
            format!("({key} IS NULL OR {key} <> $1)")
        );
        let present = Expr::Presence {
            value: Box::new(customer()),
            present: false,
        };
        assert_eq!(condition(&present, &S).unwrap(), format!("({key} IS NULL)"));
        assert!(condition(&customer(), &S).is_err());
    }
}
