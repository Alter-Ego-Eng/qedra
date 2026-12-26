//! The value of an expression of the model on facts that may be partly
//! unknown. On facts that are known it is the gate's (`Qed.InstanceGate`);
//! otherwise it is what every value the unknown ones may have gives, or
//! unknown, with why. The model is evaluated as written, in its own units,
//! so a result says numbers as the model does.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;

use qed_model::clock;
use qed_model::expr::{lowercase, slice, text_shape};
use qed_model::ir::{
    BinaryOp, Collected, Expr, Extremum, Function, ListEnd, Operation, Sensitivity, UnaryOp, Unit,
};

use crate::compare::compare;
use crate::lists::Pair;
use crate::number::{Rat, Span};
use crate::program::ratio;
use crate::value::{CauseKey, List, Reason, Val, Why, bounds, is_number};
use crate::world::{World, unknown};

/// The rule takes too much work: it has no value.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stop;

pub(crate) type Out<T> = Result<T, Stop>;

/// How deep values may be within one another, those of the operations they
/// call included: an operation that calls itself ends at this depth, not at
/// the end of the stack.
const DEPTH: usize = 4000;

/// A name in scope: an element of a list, a parameter of an operation.
#[derive(Debug, Clone)]
pub(crate) struct Bound<'p> {
    pub name: &'p str,
    pub val: Val<'p>,
    pub unit: Option<&'p Unit>,
    /// How well what it holds is protected.
    pub mark: Option<&'p Sensitivity>,
    /// Its place in its list, from 1; none for a parameter.
    pub place: Option<usize>,
}

pub(crate) type Env<'p> = Vec<Bound<'p>>;

/// A condition, decided or not.
#[derive(Debug, Clone)]
pub(crate) enum Truth {
    Yes,
    No,
    Maybe(Why),
}

impl Truth {
    pub fn of(b: bool) -> Truth {
        if b { Truth::Yes } else { Truth::No }
    }

    pub fn not(self) -> Truth {
        match self {
            Truth::Yes => Truth::No,
            Truth::No => Truth::Yes,
            maybe => maybe,
        }
    }

    pub fn is(&self, b: bool) -> bool {
        matches!((self, b), (Truth::Yes, true) | (Truth::No, false))
    }

    fn val<'p>(self) -> Val<'p> {
        match self {
            Truth::Yes => Val::Bool(true),
            Truth::No => Val::Bool(false),
            Truth::Maybe(why) => Val::Unknown { why, absent: false },
        }
    }
}

/// A condition asked of each element of a list.
pub(crate) struct Each<'p> {
    /// Of all of them, rather than of one.
    pub all: bool,
    /// What each binds.
    pub items: Vec<Env<'p>>,
    /// Why there may be more, and what one of those would bind.
    pub more: Option<(Why, Option<Env<'p>>)>,
    pub body: &'p Expr,
}

/// What quantifies.
pub(crate) enum Range<'p> {
    Each(Each<'p>),
    /// Its list is that of an object that is absent.
    Absent,
    Unknown(Why),
}

/// The evaluation of one rule on one object, within its steps.
pub(crate) struct Eval<'w, 'p> {
    pub world: &'w World<'p>,
    pub at: usize,
    pub most: u64,
    pub steps: Cell<u64>,
    depth: Cell<usize>,
}

impl<'w, 'p> Eval<'w, 'p> {
    pub fn new(world: &'w World<'p>, at: usize, most: u64) -> Self {
        Eval {
            world,
            at,
            most,
            steps: Cell::new(0),
            depth: Cell::new(0),
        }
    }

    pub(crate) fn step(&self, n: usize) -> Out<()> {
        clock::look();
        let steps = self.steps.get().saturating_add(n as u64);
        if steps > self.most {
            return Err(Stop);
        }
        self.steps.set(steps);
        Ok(())
    }

    /// Something that has no exact value.
    pub(crate) fn no_value(&self, text: &str) -> Why {
        self.world.reason(Reason {
            cause: CauseKey::NoValue,
            object: None,
            feature: None,
            text: text.into(),
        })
    }

    pub(crate) fn number(&self, span: Option<Span>, why: Why) -> Val<'p> {
        match span {
            Some(s) => Val::within(s, why),
            None => {
                let large = self.no_value("a number beyond 128 bits");
                Val::Num(Span::ANY, why.and(&large))
            }
        }
    }

    /// Whether a condition holds. One that reads a value that is absent
    /// does not.
    pub fn truth(&self, env: &mut Env<'p>, e: &'p Expr) -> Out<Truth> {
        Ok(match self.eval(env, e)? {
            Val::Bool(b) => Truth::of(b),
            Val::Absent => Truth::No,
            Val::Unknown { why, .. } => Truth::Maybe(why),
            _ => Truth::Maybe(self.no_value("a condition that is neither true nor false")),
        })
    }

    /// The value of an attribute of an object.
    pub(crate) fn attribute(&self, object: usize, id: &str) -> Val<'p> {
        match self.world.objects[object].values.get(id) {
            Some(v) => v.clone(),
            None => Val::Unknown {
                why: self.no_value("an attribute the object does not have"),
                absent: true,
            },
        }
    }

    pub(crate) fn end(&self, object: usize, id: &str) -> Val<'p> {
        match self.world.objects[object].links.get(id) {
            Some(v) => v.clone(),
            None => Val::Unknown {
                why: self.no_value("an end the object does not have"),
                absent: true,
            },
        }
    }

    /// What `read` gives of the object a value holds.
    fn of(&self, v: Val<'p>, read: impl Fn(usize) -> Val<'p>, other: Val<'p>) -> Val<'p> {
        match v {
            Val::Object(o) => read(o),
            Val::Absent => Val::Absent,
            Val::Unknown { why, absent: false } => match other {
                Val::Num(s, _) => Val::within(s, why),
                Val::List(l) => Val::List(Rc::new(List {
                    items: Vec::new(),
                    more: Some(why),
                    least: l.least,
                    most: l.most,
                })),
                Val::Unknown { absent, .. } => Val::Unknown { why, absent },
                _ => Val::Unknown { why, absent: true },
            },
            v => Val::Unknown {
                why: v.why(),
                absent: true,
            },
        }
    }

    fn bound<'e>(&self, env: &'e Env<'p>, name: &str) -> Option<&'e Bound<'p>> {
        env.iter().rev().find(|b| b.name == name)
    }

    fn two(&self, env: &mut Env<'p>, a: &'p Expr, b: &'p Expr) -> Out<(Val<'p>, Val<'p>)> {
        Ok((self.eval(env, a)?, self.eval(env, b)?))
    }

    pub fn eval(&self, env: &mut Env<'p>, e: &'p Expr) -> Out<Val<'p>> {
        self.step(1)?;
        let depth = self.depth.get();
        if depth >= DEPTH {
            return Err(Stop);
        }
        self.depth.set(depth + 1);
        let v = self.value(env, e);
        self.depth.set(depth);
        v
    }

    fn value(&self, env: &mut Env<'p>, e: &'p Expr) -> Out<Val<'p>> {
        Ok(match e {
            Expr::BoolLit { value } => Val::Bool(*value),
            Expr::IntLit { value } => Val::number(Rat::int(*value)),
            Expr::DecimalLit { value } => {
                self.number(Rat::parse(value).map(Span::at), Why::Nothing)
            }
            Expr::StringLit { value } => Val::Text(value.as_str().into()),
            Expr::EnumLit { literal } => Val::Literal(literal),
            Expr::AttrRef { attr } => self.attribute(self.at, attr),
            Expr::ParamRef { name } => match self.bound(env, name) {
                Some(b) => b.val.clone(),
                None => Val::Unknown {
                    why: self.world.reason(Reason {
                        cause: CauseKey::NotDefined,
                        object: None,
                        feature: None,
                        text: format!("the parameter {name}, which facts do not give").into(),
                    }),
                    absent: true,
                },
            },
            Expr::DerivedRef { derived } => match self.world.program.derived(derived) {
                Some(d) => self.eval(&mut Vec::new(), &d.value)?,
                None => self.nothing("a derived value the model does not have"),
            },
            Expr::Member { object, attr } => {
                let o = self.eval(env, object)?;
                let other = match self.world.program.attribute(attr) {
                    Some(a) => unknown(a, Why::Nothing, true),
                    None => Val::Absent,
                };
                self.of(o, |o| self.attribute(o, attr), other)
            }
            Expr::Linked { end } => self.end(self.at, end),
            Expr::LinkedFrom { object, end } => {
                let o = self.eval(env, object)?;
                let absent = self
                    .world
                    .program
                    .end(end)
                    .is_none_or(|e| e.multiplicity.lower == 0);
                let other = Val::Unknown {
                    why: Why::Nothing,
                    absent,
                };
                self.of(o, |o| self.end(o, end), other)
            }
            Expr::Unary { op, operand } => match op {
                UnaryOp::Not => self.truth(env, operand)?.not().val(),
                UnaryOp::Neg => self.map(env, operand, Span::neg)?,
            },
            Expr::Binary { op, lhs, rhs } => self.binary(env, op, lhs, rhs)?,
            Expr::Formula { body } => self.eval(env, body)?,
            Expr::Apply {
                function,
                argument,
                others,
            } => self.function(env, function, argument, others)?,
            Expr::Convert {
                value,
                unit,
                factor,
            } => {
                let v = self.eval(env, value)?;
                match self.unit_of(env, value) {
                    // A number written with its unit is of that unit.
                    None if *factor == 1 => v,
                    from => {
                        let times = from
                            .and_then(|f| ratio(f, unit))
                            .unwrap_or_else(|| Rat::int(*factor));
                        self.over(v, |s| s.mul(Span::at(times)))
                    }
                }
            }
            Expr::Choice {
                condition,
                chosen,
                other,
            } => match self.truth(env, condition)? {
                Truth::Yes => self.eval(env, chosen)?,
                Truth::No => self.eval(env, other)?,
                Truth::Maybe(why) => {
                    let (a, b) = self.two(env, chosen, other)?;
                    a.or(b, why)
                }
            },
            Expr::Presence { value, present } => match self.eval(env, value)? {
                Val::Absent => Val::Bool(!present),
                Val::Unknown { why, absent: true } => Val::Unknown { why, absent: false },
                _ => Val::Bool(*present),
            },
            Expr::KindTest { value, kind } => match self.eval(env, value)? {
                Val::Object(o) => {
                    let class = self.world.objects[o].class;
                    Val::Bool(self.world.program.conforms(class, kind))
                }
                Val::Absent => Val::Bool(false),
                v => Val::Unknown {
                    why: v.why(),
                    absent: false,
                },
            },
            Expr::Count { list } => self.count(self.attribute(self.at, list)),
            Expr::LinkedCount { end } => self.count(self.end(self.at, end)),
            Expr::Sum { list } => self.sum(list)?,
            Expr::Extreme {
                list,
                extremum,
                empty,
            } => self.extreme(list, *extremum == Extremum::Largest, *empty)?,
            Expr::EndOf { list, which } => self.end_of(list, which)?,
            Expr::Accumulate { var, list, value } => {
                let l = self.list_of(list)?;
                let each = self.over_attribute(var, list, &l);
                self.accumulate(env, each, value)?
            }
            Expr::LinkedSum { var, end, value } => {
                let l = self.end(self.at, end);
                let each = self.over_end(var, end, l);
                self.accumulate(env, each, value)?
            }
            Expr::Exists { .. }
            | Expr::ForAll { .. }
            | Expr::ElementsOf { .. }
            | Expr::Parts { .. }
            | Expr::LinkedEach { .. }
            | Expr::Consecutive { .. }
            | Expr::EachWord { .. } => self.quantified(env, e)?.val(),
            Expr::Distinct {
                var,
                other,
                list,
                filter,
                same,
            } => match self.pair(env, var, other, list, filter, same)? {
                Pair::Same(..) => Val::Bool(false),
                Pair::None => Val::Bool(true),
                Pair::Maybe(why) => Val::Unknown { why, absent: false },
            },
            Expr::AllDistinct { parts } => self.all_distinct(parts)?,
            Expr::OneOf {
                value,
                object,
                parts,
            } => {
                let (v, o) = self.two(env, value, object)?;
                self.one_of(&v, &o, parts)?
            }
            Expr::Reachable {
                value,
                origin,
                edges,
                source,
                target,
            } => {
                let (v, o) = self.two(env, value, origin)?;
                self.reachable(&v, o, edges, source, target)?
            }
            Expr::Repeat {
                var,
                start,
                step,
                stop,
                rounds,
            } => self.repeat(env, var, start, step, stop, *rounds)?,
            Expr::Invoke { operation, args } => {
                let Some(op) = self.world.program.operation(operation) else {
                    return Ok(self.nothing("an operation the model does not have"));
                };
                self.invoke(env, op, args)?
            }
            Expr::PowerOfTwo { exponent } => self.map(env, exponent, |s| {
                s.each(|r| {
                    let k = u32::try_from(r.whole()?).ok()?;
                    Some(Rat::int(2i128.checked_pow(k)?))
                })
            })?,
            Expr::Length { text } => match self.eval(env, text)? {
                Val::Text(t) => {
                    self.step(t.len() / 16)?;
                    Val::number(Rat::int(t.chars().count() as i64))
                }
                Val::Unknown { why, absent: false } => {
                    Val::within(Span::from(Some(Rat::ZERO), None), why)
                }
                v => v,
            },
            Expr::Contains { text, part } => {
                let (t, p) = self.two(env, text, part)?;
                self.texts(&t, &p, |t, p| Val::Bool(t.contains(p)), Val::Bool(false))?
            }
            Expr::Concat { first, second } => {
                let (a, b) = self.two(env, first, second)?;
                let join = |a: &str, b: &str| Val::Text(format!("{a}{b}").into());
                self.texts(&a, &b, join, Val::Absent)?
            }
            Expr::Lowercase { text } => match self.eval(env, text)? {
                Val::Text(t) => {
                    self.step(t.len() / 16)?;
                    Val::Text(lowercase(&t).into())
                }
                v => v,
            },
            Expr::TextTest { text, shape } => match self.eval(env, text)? {
                Val::Text(t) => {
                    self.step(t.len() / 16)?;
                    Val::Bool(text_shape(shape, &t))
                }
                Val::Absent => Val::Bool(false),
                v => v,
            },
            Expr::Slice { text, start, end } => {
                let t = self.eval(env, text)?;
                let (a, b) = self.two(env, start, end)?;
                let place = |v: &Val<'_>| match v {
                    Val::Num(s, _) => s.point().and_then(Rat::whole),
                    _ => None,
                };
                match (&t, place(&a), place(&b)) {
                    (Val::Absent, _, _) => Val::Absent,
                    (Val::Text(t), Some(a), Some(b)) => {
                        self.step(t.len() / 16)?;
                        Val::Text(slice(t, a, b).into())
                    }
                    _ => Val::Unknown {
                        why: t.why().and(&a.why()).and(&b.why()),
                        absent: false,
                    },
                }
            }
            Expr::Spell {
                var,
                index,
                text,
                value,
            } => self.spell(env, var, index, text, value)?,
            // Read only after an event.
            Expr::Before { .. } => self.nothing("a value before an event"),
        })
    }

    pub(crate) fn nothing(&self, text: &str) -> Val<'p> {
        Val::Unknown {
            why: self.no_value(text),
            absent: true,
        }
    }

    /// A number made from another.
    fn map(
        &self,
        env: &mut Env<'p>,
        e: &'p Expr,
        f: impl Fn(Span) -> Option<Span>,
    ) -> Out<Val<'p>> {
        let v = self.eval(env, e)?;
        Ok(self.over(v, f))
    }

    fn over(&self, v: Val<'p>, f: impl Fn(Span) -> Option<Span>) -> Val<'p> {
        match v {
            Val::Num(s, why) => self.number(f(s), why),
            v => v,
        }
    }

    /// A number made from two, absent when one of them is.
    pub(crate) fn both(
        &self,
        a: Val<'p>,
        b: Val<'p>,
        f: impl Fn(Span, Span) -> Option<Span>,
    ) -> Val<'p> {
        match (a, b) {
            (Val::Num(x, w), Val::Num(y, v)) => self.number(f(x, y), w.and(&v)),
            (Val::Absent, _) | (_, Val::Absent) => Val::Absent,
            (a, b) => Val::Unknown {
                why: a.why().and(&b.why()),
                absent: true,
            },
        }
    }

    fn binary(
        &self,
        env: &mut Env<'p>,
        op: &BinaryOp,
        lhs: &'p Expr,
        rhs: &'p Expr,
    ) -> Out<Val<'p>> {
        // What one side settles is settled, whatever the other is.
        if let BinaryOp::And | BinaryOp::Or = op {
            let settles = *op == BinaryOp::Or;
            let l = self.truth(env, lhs)?;
            if l.is(settles) {
                return Ok(Val::Bool(settles));
            }
            let r = self.truth(env, rhs)?;
            return Ok(match (l, r) {
                (_, r) if r.is(settles) => Val::Bool(settles),
                (Truth::Maybe(a), Truth::Maybe(b)) => Truth::Maybe(a.and(&b)).val(),
                (Truth::Maybe(a), _) | (_, Truth::Maybe(a)) => Truth::Maybe(a).val(),
                _ => Val::Bool(!settles),
            });
        }
        let (a, b) = self.two(env, lhs, rhs)?;
        Ok(match op {
            BinaryOp::Add => self.both(a, b, Span::add),
            BinaryOp::Sub => self.both(a, b, |x, y| x.add(y.neg()?)),
            BinaryOp::Mul => self.both(a, b, Span::mul),
            BinaryOp::Div => self.divided(a, b),
            BinaryOp::Pow => self.power(a, b),
            _ => compare(op, &a, &b).val(),
        })
    }

    fn divided(&self, a: Val<'p>, b: Val<'p>) -> Val<'p> {
        if let (Val::Num(_, w), Val::Num(y, v)) = (&a, &b)
            && y.has_zero()
        {
            let why = w.and(v);
            // By zero, or by a number that may be.
            let zero = y
                .point()
                .map_or(Why::Nothing, |_| self.no_value("a division by zero"));
            return Val::Num(Span::ANY, why.and(&zero));
        }
        self.both(a, b, |x, y| x.mul(y.inverse()?))
    }

    fn power(&self, a: Val<'p>, b: Val<'p>) -> Val<'p> {
        let exponent = match &b {
            Val::Num(s, _) => s.point(),
            _ => None,
        };
        match (exponent.map(Rat::whole), a, b) {
            (_, Val::Absent, _) | (_, _, Val::Absent) => Val::Absent,
            (Some(Some(k)), Val::Num(x, why), _) if k.unsigned_abs() <= 1024 => {
                // An even power of a number is of its size.
                let x = if k % 2 == 0 { x.abs() } else { Some(x) };
                let mut out = Some(Span::at(Rat::int(1)));
                for _ in 0..k.unsigned_abs() {
                    out = out.and_then(|o| o.mul(x?));
                }
                if k < 0 {
                    if out.is_some_and(Span::has_zero) {
                        let zero = self.no_value("a division by zero");
                        return Val::Num(Span::ANY, why.and(&zero));
                    }
                    out = out.and_then(Span::inverse);
                }
                self.number(out, why)
            }
            (_, a, b) => {
                let why = a.why().and(&b.why());
                let why = match exponent {
                    Some(_) => why.and(&self.no_value("a power that is not a whole number")),
                    None => why,
                };
                Val::Unknown { why, absent: true }
            }
        }
    }

    fn function(
        &self,
        env: &mut Env<'p>,
        f: &Function,
        argument: &'p Expr,
        others: &'p [Expr],
    ) -> Out<Val<'p>> {
        let first = self.eval(env, argument)?;
        Ok(match f {
            Function::Min | Function::Max => {
                let mut out = first;
                for o in others {
                    let v = self.eval(env, o)?;
                    out = self.both(out, v, |a, b| Some(a.extreme(b, *f == Function::Max)));
                }
                out
            }
            Function::Floor | Function::Ceiling => {
                let mut v = first;
                // `⌊x / k⌋` as lowered: the divisor is the other argument.
                if let Some(k) = others.first() {
                    let k = self.eval(env, k)?;
                    v = self.divided(v, k);
                }
                self.over(v, |s| {
                    s.each(|r| match f {
                        Function::Floor => Some(r.floor()),
                        _ => r.ceiling(),
                    })
                })
            }
            Function::Abs => self.over(first, Span::abs),
            Function::Sqrt => match first {
                Val::Num(s, why) => self.root(s, why),
                v => v,
            },
            Function::Exp | Function::Ln | Function::Sin | Function::Cos | Function::Tan => {
                let name = format!("{f:?}").to_lowercase();
                let none = self.no_value(&format!("{name}(…), which has no exact value"));
                match first {
                    Val::Absent => Val::Absent,
                    v => Val::Num(Span::ANY, v.why().and(&none)),
                }
            }
        })
    }

    /// A square root: exact when it is one, else between the two numbers
    /// with nine decimals around it, which decide most comparisons.
    fn root(&self, s: Span, why: Why) -> Val<'p> {
        use crate::number::End;
        let zero = End::At(Rat::ZERO);
        if s.lo < zero {
            let below = self.no_value("the square root of a number below zero");
            return Val::Num(Span::ANY, if s.hi < zero { below } else { why });
        }
        let end = |e: End, up: bool| match e {
            End::At(r) => r.root().map(|(a, b)| End::At(if up { b } else { a })),
            e => Some(e),
        };
        let Some(out) = end(s.lo, false)
            .zip(end(s.hi, true))
            .map(|(lo, hi)| Span { lo, hi })
        else {
            return self.number(None, why);
        };
        if why.is_nothing() && out.point().is_none() {
            return Val::Num(
                out,
                self.no_value("a square root, which has no exact value"),
            );
        }
        Val::within(out, why)
    }

    fn repeat(
        &self,
        env: &mut Env<'p>,
        var: &'p str,
        start: &'p Expr,
        step: &'p Expr,
        stop: &'p Expr,
        rounds: i64,
    ) -> Out<Val<'p>> {
        let mut x = self.eval(env, start)?;
        for _ in 0..rounds {
            let bind = |val| Bound {
                name: var,
                val,
                unit: None,
                mark: None,
                place: None,
            };
            env.push(bind(x.clone()));
            let next = match self.truth(env, stop) {
                Ok(Truth::Yes) => Ok(None),
                Ok(Truth::No) => self.eval(env, step).map(Some),
                // How many rounds it takes is not known.
                Ok(Truth::Maybe(why)) => {
                    env.pop();
                    return Ok(Val::Num(Span::ANY, why));
                }
                Err(e) => Err(e),
            };
            env.pop();
            match next? {
                None => return Ok(x),
                Some(v) => x = v,
            }
        }
        Ok(x)
    }

    fn invoke(&self, env: &mut Env<'p>, op: &'p Operation, args: &'p [Expr]) -> Out<Val<'p>> {
        let mut inner = Vec::new();
        for (p, a) in op.params.iter().zip(args) {
            inner.push(Bound {
                name: &p.name,
                val: self.eval(env, a)?,
                unit: p.unit.as_ref(),
                mark: p.sensitivity.as_ref(),
                place: None,
            });
        }
        if op.cases.is_empty() {
            let why = self.world.reason(Reason {
                cause: CauseKey::NotDefined,
                object: None,
                feature: None,
                text: format!(
                    "the operation {}, which the model does not define",
                    qed_model::tuml::names::words(&op.name)
                )
                .into(),
            });
            return Ok(if is_number(&op.result.r#type) {
                Val::Num(Span::ANY, why)
            } else {
                Val::Unknown { why, absent: false }
            });
        }
        self.cases(&mut inner, op)
    }

    /// The first case that applies.
    fn cases(&self, env: &mut Env<'p>, op: &'p Operation) -> Out<Val<'p>> {
        // What an unknown condition may have chosen, with why.
        let mut may: Vec<(Val<'p>, Why)> = Vec::new();
        let mut last = None;
        for case in &op.cases {
            let holds = match &case.condition {
                None => Truth::Yes,
                Some(c) => self.truth(env, c)?,
            };
            if holds.is(false) {
                continue;
            }
            let v = match &case.result {
                Some(r) => self.eval(env, r)?,
                None => self.nothing("an operation that refuses"),
            };
            match holds {
                Truth::Maybe(why) => may.push((v, why)),
                _ => {
                    last = Some(v);
                    break;
                }
            }
        }
        let mut out = last.unwrap_or_else(|| self.nothing("an operation that refuses"));
        while let Some((v, why)) = may.pop() {
            out = v.or(out, why);
        }
        Ok(out)
    }

    fn texts(
        &self,
        a: &Val<'p>,
        b: &Val<'p>,
        f: impl Fn(&str, &str) -> Val<'p>,
        absent: Val<'p>,
    ) -> Out<Val<'p>> {
        Ok(match (a, b) {
            (Val::Text(a), Val::Text(b)) => {
                self.step((a.len() + b.len()) / 16)?;
                f(a, b)
            }
            (Val::Absent, _) | (_, Val::Absent) => absent,
            (a, b) => Val::Unknown {
                why: a.why().and(&b.why()),
                absent: matches!(absent, Val::Absent),
            },
        })
    }

    fn spell(
        &self,
        env: &mut Env<'p>,
        var: &'p str,
        index: &'p str,
        text: &'p Expr,
        value: &'p Expr,
    ) -> Out<Val<'p>> {
        let t = match self.eval(env, text)? {
            Val::Text(t) => t,
            v => return Ok(v),
        };
        let (mut out, mut whys) = (String::new(), Vec::new());
        for (i, c) in t.chars().enumerate() {
            let bind = |name, val| Bound {
                name,
                val,
                unit: None,
                mark: None,
                place: Some(i + 1),
            };
            env.push(bind(var, Val::Text(c.to_string().into())));
            env.push(bind(index, Val::number(Rat::int(i as i64 + 1))));
            let v = self.eval(env, value);
            env.truncate(env.len() - 2);
            match v? {
                Val::Text(t) => {
                    self.step(t.len() / 16)?;
                    out.push_str(&t);
                }
                v => whys.push(v.why()),
            }
        }
        Ok(if whys.is_empty() {
            Val::Text(out.into())
        } else {
            Val::Unknown {
                why: Why::all(whys),
                absent: false,
            }
        })
    }

    /// The unit of a value that can be converted, as the resolver finds it
    /// (`crates/model/src/tuml/resolve/conversions.rs`).
    pub fn unit_of(&self, env: &Env<'p>, e: &'p Expr) -> Option<&'p Unit> {
        let of = |id: &str| self.world.program.attribute(id)?.unit.as_ref();
        match e {
            Expr::AttrRef { attr } | Expr::Before { attr } | Expr::Member { attr, .. } => of(attr),
            Expr::Sum { list } | Expr::Extreme { list, .. } | Expr::EndOf { list, .. } => of(list),
            Expr::ParamRef { name } => self.bound(env, name)?.unit,
            Expr::Unary { operand, .. } => self.unit_of(env, operand),
            Expr::Binary {
                op: BinaryOp::Add | BinaryOp::Sub,
                lhs,
                rhs,
            } => self.unit_of(env, lhs).or_else(|| self.unit_of(env, rhs)),
            Expr::Convert { unit, .. } => Some(unit),
            _ => None,
        }
    }

    /// The strictest mark of what an expression reads.
    pub fn mark_of(&self, env: &Env<'p>, e: &'p Expr) -> Option<&'p Sensitivity> {
        crate::explain::mark(self.world.program, env, e, &mut HashSet::new())
    }
}
