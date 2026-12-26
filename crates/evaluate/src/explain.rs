//! Why a condition fails: the comparisons that do not hold, with what was
//! measured, its bound and how far it is.

use std::collections::HashSet;

use qed_model::ir::{BinaryOp, Expr, Function, Sensitivity, UnaryOp};
use qed_model::library::{Finding, Relation, Way};
use qed_model::tuml;

use crate::eval::{Env, Eval, Range, Stop, Truth};
use crate::lists::Pair;
use crate::program::{Program, stricter};
use crate::value::Val;

/// Who may see the values.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shown {
    pub personal: bool,
}

impl Shown {
    fn hides(self, mark: Option<&Sensitivity>) -> bool {
        match mark {
            None => false,
            Some(Sensitivity::Personal) => !self.personal,
            Some(Sensitivity::Secret) => true,
        }
    }
}

/// What makes a rule fail, as findings.
pub(crate) struct Explain<'w, 'p> {
    pub eval: Eval<'w, 'p>,
    pub shown: Shown,
    pub findings: Vec<Finding>,
    /// How many choices were met.
    pub choices: i64,
}

impl<'w, 'p> Explain<'w, 'p> {
    /// Say why `e`, which is not `wanted`, is not.
    pub fn why_not(
        &mut self,
        env: &mut Env<'p>,
        e: &'p Expr,
        wanted: bool,
        ways: &[Way],
    ) -> Result<(), Stop> {
        match e {
            Expr::Formula { body } => self.why_not(env, body, wanted, ways),
            Expr::DerivedRef { derived } => match self.eval.world.program.derived(derived) {
                Some(d) => {
                    // Its value sees no name of the condition it is in, but
                    // the elements it was read on stay said.
                    self.why_not(env, &d.value, wanted, ways)
                }
                None => Ok(()),
            },
            Expr::Unary {
                op: UnaryOp::Not,
                operand,
            } => self.why_not(env, operand, !wanted, ways),
            Expr::Binary {
                op: BinaryOp::And | BinaryOp::Or,
                lhs,
                rhs,
            } => {
                let mut at_fault = Vec::new();
                for side in [lhs, rhs] {
                    if self.eval.truth(env, side)?.is(!wanted) {
                        at_fault.push(side);
                    }
                }
                // Both sides of `and` have to hold; one of `or` is enough.
                let and = matches!(e, Expr::Binary { op, .. } if *op == BinaryOp::And);
                let mut out = self.ways(and != wanted, at_fault.len());
                for side in at_fault {
                    self.why_not(env, side, wanted, &out.next(ways))?;
                }
                Ok(())
            }
            Expr::Choice {
                condition,
                chosen,
                other,
            } => match self.eval.truth(env, condition)? {
                Truth::Yes => self.why_not(env, chosen, wanted, ways),
                Truth::No => self.why_not(env, other, wanted, ways),
                Truth::Maybe(_) => self.say(env, e, wanted, ways),
            },
            Expr::Binary { op, lhs, rhs } => self.compared(env, e, op, (lhs, rhs), wanted, ways),
            Expr::Distinct {
                var,
                other,
                list,
                filter,
                same,
            } if wanted => {
                let found = self.eval.pair(env, var, other, list, filter, same)?;
                let Pair::Same(two) = found else {
                    return self.say(env, e, wanted, ways);
                };
                env.extend(*two);
                let said = self.say(env, e, wanted, ways);
                env.truncate(env.len() - 2);
                said
            }
            e => {
                let Some(Range::Each(each)) = self.eval.range(env, e)? else {
                    return self.say(env, e, wanted, ways);
                };
                let before = self.findings.len();
                // Each element at fault of `each`; every one of `there is`.
                let mut at_fault = Vec::new();
                for names in each.items {
                    if self.eval.under(env, names.clone(), each.body)?.is(!wanted) {
                        at_fault.push(names);
                    }
                }
                let mut out = self.ways(each.all != wanted, at_fault.len());
                for names in at_fault {
                    let n = env.len();
                    env.extend(names);
                    let said = self.why_not(env, each.body, wanted, &out.next(ways));
                    env.truncate(n);
                    said?;
                }
                if self.findings.len() == before {
                    self.say(env, e, wanted, ways)?;
                }
                Ok(())
            }
        }
    }

    /// The ways out of what fails for `n` reasons: a choice when putting one
    /// of them right is enough.
    fn ways(&mut self, one_is_enough: bool, n: usize) -> Ways {
        let choice = (one_is_enough && n > 1).then(|| {
            self.choices += 1;
            self.choices
        });
        Ways { choice, way: 0 }
    }

    /// The elements the names in scope hold, outermost first.
    fn path(&self, env: &Env<'p>) -> Vec<String> {
        env.iter()
            .filter_map(|b| {
                let place = b.place?;
                Some(match &b.val {
                    Val::Object(o) => self.eval.world.objects[*o].name.to_string(),
                    _ => place.to_string(),
                })
            })
            .collect()
    }

    fn mark(&self, env: &Env<'p>, e: &'p Expr) -> Option<&'p Sensitivity> {
        self.eval.mark_of(env, e)
    }

    fn finding(&self, env: &Env<'p>, e: &'p Expr, wanted: bool, ways: &[Way]) -> Finding {
        let text = if wanted {
            tuml::condition_text(e)
        } else {
            tuml::condition_text(&Expr::Unary {
                op: UnaryOp::Not,
                operand: Box::new(e.clone()),
            })
        };
        Finding {
            condition: text.unwrap_or_else(|_| "a condition that cannot be written".into()),
            path: self.path(env),
            object: None,
            feature: None,
            measured: None,
            relation: None,
            bound: None,
            unit: None,
            difference: None,
            ways: ways.to_vec(),
            hidden: false,
        }
    }

    /// A condition that compares nothing.
    fn say(
        &mut self,
        env: &mut Env<'p>,
        e: &'p Expr,
        wanted: bool,
        ways: &[Way],
    ) -> Result<(), Stop> {
        let mut f = self.finding(env, e, wanted, ways);
        let read = match e {
            Expr::AttrRef { .. } | Expr::Member { .. } | Expr::ParamRef { .. } => {
                f.relation = Some(Relation::Equal);
                f.bound = Some(wanted.to_string());
                Some(e)
            }
            Expr::TextTest { text, .. } | Expr::Contains { text, .. } => Some(text.as_ref()),
            Expr::Presence { value, .. } | Expr::KindTest { value, .. } => Some(value.as_ref()),
            _ => None,
        };
        if let Some(x) = read {
            (f.object, f.feature) = self.place(env, x)?;
            if self.shown.hides(self.mark(env, x)) {
                f.hidden = true;
            } else {
                let v = self.eval.eval(env, x)?;
                f.measured = self.text(&v);
            }
        }
        self.findings.push(f);
        Ok(())
    }

    fn compared(
        &mut self,
        env: &mut Env<'p>,
        e: &'p Expr,
        op: &BinaryOp,
        (lhs, rhs): (&'p Expr, &'p Expr),
        wanted: bool,
        ways: &[Way],
    ) -> Result<(), Stop> {
        // `(a or b) is equal to false`: why the condition is what it is.
        if let BinaryOp::Eq | BinaryOp::Ne = op {
            for (x, other) in [(lhs, rhs), (rhs, lhs)] {
                if let Expr::BoolLit { value } = other
                    && !read_as_is(x)
                {
                    let same = (*op == BinaryOp::Eq) == wanted;
                    return self.why_not(env, x, *value == same, ways);
                }
            }
        }
        let relation = match op {
            BinaryOp::Eq => Relation::Equal,
            BinaryOp::Ne => Relation::Different,
            BinaryOp::Lt | BinaryOp::Earlier => Relation::Less,
            BinaryOp::Le => Relation::AtMost,
            BinaryOp::Gt | BinaryOp::Later => Relation::More,
            BinaryOp::Ge => Relation::AtLeast,
            _ => return self.say(env, e, wanted, ways),
        };
        let relation = if wanted { relation } else { opposite(relation) };
        // What is measured is what the facts say, on the left if both do.
        let (x, y, relation) = if constant(lhs) && !constant(rhs) {
            (rhs, lhs, turned(relation))
        } else {
            (lhs, rhs, relation)
        };
        let mut f = self.finding(env, e, wanted, ways);
        let (measured, bound) = (self.eval.eval(env, x)?, self.eval.eval(env, y)?);
        let hides = |this: &Self, e| this.shown.hides(this.mark(env, e));
        let (hide_x, hide_y) = (hides(self, x), hides(self, y));
        f.hidden = hide_x || hide_y;
        if !hide_x {
            f.measured = self.text(&measured);
        }
        if !hide_y {
            f.bound = self.text(&bound);
        }
        if !f.hidden
            && relation != Relation::Different
            && let (Val::Num(a, _), Val::Num(b, _)) = (&measured, &bound)
            && let (Some(a), Some(b)) = (a.point(), b.point())
        {
            let (high, low) = (a.max(b), a.min(b));
            f.difference = low.neg().and_then(|l| high.add(l)).map(|d| d.text());
        }
        f.relation = Some(relation);
        f.unit = match (self.unit(env, x), self.unit(env, y)) {
            // The shorter name of one unit: `square metres`, not `metres
            // times metres`.
            (Some(a), Some(b)) => Some(if b.len() < a.len() { b } else { a }),
            (a, b) => a.or(b),
        };
        (f.object, f.feature) = self.place(env, x)?;
        self.findings.push(f);
        Ok(())
    }

    /// The object and the attribute a value is read from as it is.
    fn place(
        &self,
        env: &mut Env<'p>,
        e: &'p Expr,
    ) -> Result<(Option<String>, Option<String>), Stop> {
        let name = |at: usize| self.eval.world.objects[at].name.to_string();
        let mine = || Some(name(self.eval.at));
        Ok(match e {
            Expr::Formula { body } => self.place(env, body)?,
            Expr::AttrRef { attr: id }
            | Expr::DerivedRef { derived: id }
            | Expr::Linked { end: id } => (mine(), Some(id.clone())),
            Expr::Member { object, attr: id } | Expr::LinkedFrom { object, end: id } => {
                match self.eval.eval(env, object)? {
                    Val::Object(o) => (Some(name(o)), Some(id.clone())),
                    _ => (None, Some(id.clone())),
                }
            }
            _ => (None, None),
        })
    }

    /// A value as the results write it.
    fn text(&self, v: &Val<'p>) -> Option<String> {
        Some(match v {
            Val::Num(s, _) => s.text()?,
            Val::Bool(b) => b.to_string(),
            Val::Text(t) => t.to_string(),
            Val::Time(t) if t.contains('T') => format!("{t}Z"),
            Val::Time(t) => t.to_string(),
            Val::Literal(l) => l.rsplit('.').next().unwrap_or(l).to_string(),
            Val::Object(o) => self.eval.world.objects[*o].name.to_string(),
            Val::List(_) | Val::Absent | Val::Unknown { .. } => return None,
        })
    }

    /// The name of the unit of a value.
    fn unit(&self, env: &Env<'p>, e: &'p Expr) -> Option<String> {
        if let Some(u) = self.eval.unit_of(env, e) {
            return Some(u.name.clone()).filter(|n| !n.is_empty());
        }
        let two = |a: &'p Expr, b: &'p Expr| self.unit(env, a).or_else(|| self.unit(env, b));
        match e {
            Expr::Formula { body: x }
            | Expr::Unary { operand: x, .. }
            | Expr::Accumulate { value: x, .. }
            | Expr::LinkedSum { value: x, .. } => self.unit(env, x),
            Expr::DerivedRef { derived } => self.unit(
                &Vec::new(),
                &self.eval.world.program.derived(derived)?.value,
            ),
            Expr::Invoke { operation, .. } => {
                let op = self.eval.world.program.operation(operation)?;
                op.result.unit.as_ref().map(|u| u.name.clone())
            }
            Expr::Choice { chosen, other, .. } => two(chosen, other),
            Expr::Apply {
                function:
                    Function::Abs | Function::Min | Function::Max | Function::Floor | Function::Ceiling,
                argument,
                ..
            } => self.unit(env, argument),
            Expr::Binary { op, lhs, rhs } => match op {
                BinaryOp::Add | BinaryOp::Sub => two(lhs, rhs),
                BinaryOp::Mul => match (self.unit(env, lhs), self.unit(env, rhs)) {
                    (Some(a), Some(b)) => Some(format!("{a} times {b}")),
                    (a, b) => a.or(b),
                },
                BinaryOp::Div => match (self.unit(env, lhs), self.unit(env, rhs)) {
                    (Some(a), Some(b)) if a == b => None,
                    (Some(a), Some(b)) => Some(format!("{a} divided by {b}")),
                    (None, Some(b)) => Some(format!("one divided by {b}")),
                    (a, None) => a,
                },
                _ => None,
            },
            _ => None,
        }
    }
}

/// The ways out of a choice, one after the other.
struct Ways {
    choice: Option<i64>,
    way: i64,
}

impl Ways {
    fn next(&mut self, before: &[Way]) -> Vec<Way> {
        let mut out = before.to_vec();
        if let Some(choice) = self.choice {
            self.way += 1;
            out.push(Way {
                choice,
                way: self.way,
            });
        }
        out
    }
}

fn opposite(r: Relation) -> Relation {
    match r {
        Relation::Equal => Relation::Different,
        Relation::Different => Relation::Equal,
        Relation::Less => Relation::AtLeast,
        Relation::AtMost => Relation::More,
        Relation::More => Relation::AtMost,
        Relation::AtLeast => Relation::Less,
    }
}

/// The relation read from the other side: `28 is less than the tread`.
fn turned(r: Relation) -> Relation {
    match r {
        Relation::Less => Relation::More,
        Relation::AtMost => Relation::AtLeast,
        Relation::More => Relation::Less,
        Relation::AtLeast => Relation::AtMost,
        same => same,
    }
}

/// Whether a value is written in the model, and reads no fact.
fn constant(e: &Expr) -> bool {
    matches!(
        e,
        Expr::BoolLit { .. }
            | Expr::IntLit { .. }
            | Expr::DecimalLit { .. }
            | Expr::StringLit { .. }
            | Expr::EnumLit { .. }
            | Expr::Unary { .. }
            | Expr::Binary { .. }
            | Expr::Formula { .. }
            | Expr::Apply { .. }
            | Expr::Convert { .. }
            | Expr::Choice { .. }
            | Expr::PowerOfTwo { .. }
    ) && e.children().into_iter().all(constant)
}

/// Whether a condition is a value a fact gives.
fn read_as_is(e: &Expr) -> bool {
    matches!(
        e,
        Expr::AttrRef { .. } | Expr::Member { .. } | Expr::ParamRef { .. } | Expr::BoolLit { .. }
    )
}

/// The strictest mark of what an expression reads, whatever it makes of it:
/// a length or a sum of personal data is personal.
pub(crate) fn mark<'p>(
    program: &'p Program,
    env: &Env<'p>,
    e: &'p Expr,
    seen: &mut HashSet<&'p str>,
) -> Option<&'p Sensitivity> {
    let mut out: Option<&'p Sensitivity> = None;
    let mut add = |m: Option<&'p Sensitivity>| {
        if stricter(m, out) {
            out = m;
        }
    };
    let of = |id: &str| program.attribute(id).and_then(|a| a.sensitivity.as_ref());
    match e {
        Expr::AttrRef { attr } | Expr::Before { attr } | Expr::Member { attr, .. } => {
            add(of(attr));
        }
        Expr::Count { list }
        | Expr::Sum { list }
        | Expr::Extreme { list, .. }
        | Expr::EndOf { list, .. }
        | Expr::Exists { list, .. }
        | Expr::ForAll { list, .. }
        | Expr::Accumulate { list, .. }
        | Expr::ElementsOf { list, .. }
        | Expr::Distinct { list, .. }
        | Expr::Consecutive { list, .. } => add(of(list)),
        Expr::Reachable { source, target, .. } => {
            add(of(source));
            add(of(target));
        }
        Expr::AllDistinct { parts } | Expr::OneOf { parts, .. } => {
            for p in parts {
                p.path.iter().chain(&p.key).for_each(|id| add(of(id)));
            }
        }
        Expr::ParamRef { name } => {
            add(env
                .iter()
                .rev()
                .find(|b| b.name == name)
                .and_then(|b| b.mark));
        }
        Expr::DerivedRef { derived } => {
            if seen.insert(derived)
                && let Some(d) = program.derived(derived)
            {
                add(mark(program, &Vec::new(), &d.value, seen));
            }
        }
        Expr::Invoke { operation, .. } => {
            if seen.insert(operation)
                && let Some(op) = program.operation(operation)
            {
                for c in &op.cases {
                    for x in c.condition.iter().chain(&c.result) {
                        add(mark(program, &Vec::new(), x, seen));
                    }
                }
            }
        }
        _ => {}
    }
    for c in e.children() {
        add(mark(program, env, c, seen));
    }
    out
}
