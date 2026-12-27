//! What a value of the procedures means, as a term.

use qed_cartridge_api::procedure::{Operator, Value};

use super::{Fields, Held, Meaning, Names, Script, all, any};

impl Meaning<'_> {
    /// A value as a term, read from an object.
    #[allow(clippy::too_many_lines)] // one arm for each kind of value
    pub(super) fn term(
        &self,
        s: &mut Script,
        object: &Fields,
        names: &Names,
        v: &Value,
    ) -> Result<String, String> {
        let numbers = s.numbers;
        let zero = numbers.number(0);
        let list = |id: &str| match object.get(id) {
            Some(Held::List(n, items)) => Ok((n.clone(), items.clone())),
            _ => Err(format!("{id} is no list")),
        };
        let here = |i: usize, n: &str| numbers.less(&numbers.number(i as i64), n);
        // The term of each element of a list, with the element named.
        let each = |s: &mut Script, id: &str, variable: &str, body: &Value| {
            let (n, items) = list(id)?;
            let mut out = Vec::new();
            for (i, x) in items.iter().enumerate() {
                let mut names = names.clone();
                names.push((variable.to_string(), x.clone()));
                out.push((here(i, &n), self.term(s, object, &names, body)?));
            }
            Ok::<_, String>(out)
        };
        Ok(match v {
            Value::Truth { value } => value.to_string(),
            Value::Constant { value } => {
                if i32::try_from(*value).is_err() {
                    return Err(format!("{value} is not within 32 bits"));
                }
                numbers.number(*value)
            }
            Value::Literal { literal } => numbers.number(self.literal(literal)?),
            Value::Field { attribute } => match object.get(attribute) {
                Some(Held::One(x)) => x.clone(),
                _ => return Err(format!("{attribute} is not one value")),
            },
            Value::Name { name } => {
                let found = names.iter().rev().find(|(n, _)| n == name);
                let found = found.ok_or_else(|| format!("no value named {name}"))?;
                found.1.clone()
            }
            Value::Unary { operator, operand } => {
                let x = self.term(s, object, names, operand)?;
                match operator {
                    Operator::Not => format!("(not {x})"),
                    _ => s.calculated(&Operator::Sub, &zero, &x),
                }
            }
            Value::Binary {
                operator,
                left,
                right,
            } => {
                let l = self.term(s, object, names, left)?;
                let r = self.term(s, object, names, right)?;
                match operator {
                    Operator::Add | Operator::Sub | Operator::Neg | Operator::Mul => {
                        s.calculated(operator, &l, &r)
                    }
                    Operator::Eq => format!("(= {l} {r})"),
                    Operator::Ne | Operator::Not => format!("(distinct {l} {r})"),
                    Operator::Lt => numbers.less(&l, &r),
                    Operator::Le => numbers.at_most(&l, &r),
                    Operator::Gt => numbers.less(&r, &l),
                    Operator::Ge => numbers.at_most(&r, &l),
                    Operator::And => format!("(and {l} {r})"),
                    Operator::Or => format!("(or {l} {r})"),
                }
            }
            Value::Choice {
                condition,
                chosen,
                other,
            } => {
                let c = self.term(s, object, names, condition)?;
                let x = self.term(s, object, names, chosen)?;
                let y = self.term(s, object, names, other)?;
                format!("(ite {c} {x} {y})")
            }
            Value::Count { list: l } => list(l)?.0,
            Value::Total { list: l } => {
                let (n, items) = list(l)?;
                let terms = items.iter().enumerate();
                let terms = terms.map(|(i, x)| format!("(ite {} {x} {zero})", here(i, &n)));
                let terms: Vec<String> = terms.collect();
                s.sum(&terms)
            }
            Value::Accumulate {
                variable,
                list: l,
                value,
                ..
            } => {
                let terms = each(s, l, variable, value)?;
                let terms = terms.iter().map(|(h, x)| format!("(ite {h} {x} {zero})"));
                let terms: Vec<String> = terms.collect();
                s.sum(&terms)
            }
            Value::Exists {
                variable,
                list: l,
                condition,
            } => {
                let terms = each(s, l, variable, condition)?;
                let terms = terms.iter().map(|(h, x)| format!("(and {h} {x})"));
                any(&terms.collect::<Vec<_>>())
            }
            Value::ForAll {
                variable,
                list: l,
                condition,
            } => {
                let terms = each(s, l, variable, condition)?;
                let terms = terms.iter().map(|(h, x)| format!("(or (not {h}) {x})"));
                all(&terms.collect::<Vec<_>>())
            }
            Value::Pick {
                list: l,
                largest,
                empty,
            } => {
                let (n, items) = list(l)?;
                let mut best = numbers.number(*empty);
                for (i, x) in items.iter().enumerate() {
                    let better = if *largest {
                        numbers.less(&best, x)
                    } else {
                        numbers.less(x, &best)
                    };
                    // The first element, whatever the value of an empty list.
                    let better = if i == 0 { "true" } else { &better };
                    let best_now = format!("(ite (and {} {better}) {x} {best})", here(i, &n));
                    best = s.number_named(&best_now);
                }
                best
            }
            // The gate proved the list is not empty where an end is read.
            Value::Item { list: l, last } => {
                let (n, items) = list(l)?;
                let mut x = items.first().ok_or("a list of nothing")?.clone();
                if *last {
                    for (i, item) in items.iter().enumerate().skip(1) {
                        x = format!("(ite {} {item} {x})", here(i, &n));
                    }
                }
                x
            }
            Value::Repeat {
                var,
                start,
                step,
                stop,
                rounds,
                ..
            } => {
                let start = self.term(s, object, names, start)?;
                let mut x = s.number_named(&start);
                for _ in 0..*rounds {
                    let mut names = names.clone();
                    names.push((var.clone(), x.clone()));
                    let ends = self.term(s, object, &names, stop)?;
                    let next = self.term(s, object, &names, step)?;
                    x = s.number_named(&format!("(ite {ends} {x} {next})"));
                }
                x
            }
            other => {
                return Err(format!("not written for the solver yet: {other:?}"));
            }
        })
    }
}
