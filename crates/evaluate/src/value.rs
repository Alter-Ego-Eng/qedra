//! Values that may be unknown, with why.

use std::rc::Rc;

use qed_model::ir::{Attribute, PrimType, TypeRef};
use qed_model::library::Cause;

use crate::number::{Rat, Span};

/// Why a value is not known: reasons by their place in the world's table.
/// Many reasons share what they are made of, so that joining two costs
/// nothing however many they hold.
#[derive(Debug, Clone, Default)]
pub enum Why {
    #[default]
    Nothing,
    One(u32),
    Many(Rc<[Why]>),
}

impl Why {
    pub fn is_nothing(&self) -> bool {
        matches!(self, Why::Nothing)
    }

    pub fn and(&self, other: &Why) -> Why {
        match (self, other) {
            (Why::Nothing, w) | (w, Why::Nothing) => w.clone(),
            (Why::One(a), Why::One(b)) if a == b => Why::One(*a),
            (a, b) => Why::Many(Rc::new([a.clone(), b.clone()])),
        }
    }

    pub fn all(mut whys: Vec<Why>) -> Why {
        whys.retain(|w| !w.is_nothing());
        match whys.len() {
            0 => Why::Nothing,
            1 => whys.remove(0),
            _ => Why::Many(whys.into()),
        }
    }

    /// Every reason, once, in the order they were met.
    pub fn list(&self) -> Vec<u32> {
        let (mut out, mut seen) = (Vec::new(), std::collections::HashSet::new());
        let mut shared = std::collections::HashSet::new();
        let mut todo = vec![self];
        while let Some(w) = todo.pop() {
            match w {
                Why::Nothing => {}
                Why::One(r) => {
                    if seen.insert(*r) {
                        out.push(*r);
                    }
                }
                Why::Many(parts) => {
                    if shared.insert(Rc::as_ptr(parts).cast::<Why>()) {
                        todo.extend(parts.iter().rev());
                    }
                }
            }
        }
        out
    }
}

/// What a value depends on, as the results give it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Reason<'p> {
    pub cause: CauseKey,
    pub object: Option<usize>,
    pub feature: Option<&'p str>,
    pub text: Rc<str>,
}

/// [`Cause`], which is generated without an order or a hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CauseKey {
    Unknown,
    Uncertain,
    NotGiven,
    Unfit,
    TooMuchWork,
    NoValue,
    NotDefined,
}

impl CauseKey {
    pub fn cause(self) -> Cause {
        match self {
            CauseKey::Unknown => Cause::Unknown,
            CauseKey::Uncertain => Cause::Uncertain,
            CauseKey::NotGiven => Cause::NotGiven,
            CauseKey::Unfit => Cause::Unfit,
            CauseKey::TooMuchWork => Cause::TooMuchWork,
            CauseKey::NoValue => Cause::NoValue,
            CauseKey::NotDefined => Cause::NotDefined,
        }
    }

    /// Whether another value could take its place.
    pub fn is_unknown(self) -> bool {
        matches!(
            self,
            CauseKey::Unknown | CauseKey::Uncertain | CauseKey::NotGiven | CauseKey::Unfit
        )
    }
}

/// A value, known or not.
#[derive(Debug, Clone)]
pub enum Val<'p> {
    /// A number: one, or one of those of a span, with why it is not known.
    Num(Span, Why),
    Bool(bool),
    Text(Rc<str>),
    /// A moment or a date, written so that the order of the texts is that
    /// of the times.
    Time(Rc<str>),
    /// A value of an enumeration, by its identifier.
    Literal(&'p str),
    Object(usize),
    List(Rc<List<'p>>),
    /// An optional value or an end that holds nothing.
    Absent,
    Unknown {
        why: Why,
        /// Whether it may be absent.
        absent: bool,
    },
}

/// A list, of which there may be more than is known.
#[derive(Debug)]
pub struct List<'p> {
    pub items: Vec<Val<'p>>,
    /// Why there may be more.
    pub more: Option<Why>,
    pub least: Option<i64>,
    pub most: Option<i64>,
}

impl<'p> Val<'p> {
    pub fn number(r: Rat) -> Val<'p> {
        Val::Num(Span::at(r), Why::Nothing)
    }

    /// A number within a span; one that holds a single number is known,
    /// whatever made it.
    pub fn within(span: Span, why: Why) -> Val<'p> {
        if span.point().is_some() {
            Val::Num(span, Why::Nothing)
        } else {
            Val::Num(span, why)
        }
    }

    /// A value of an attribute that is not known: a number has the bounds of
    /// the attribute's range, unless the value given does not fit them.
    pub fn unknown_of(a: &Attribute, why: Why, fits: bool) -> Val<'p> {
        let optional = a.multiplicity.lower == 0 && a.multiplicity.upper == Some(1);
        if optional || !is_number(&a.r#type) {
            return Val::Unknown {
                why,
                absent: optional,
            };
        }
        Val::within(if fits { bounds(a) } else { Span::ANY }, why)
    }

    /// Why it is not known.
    pub fn why(&self) -> Why {
        match self {
            Val::Num(_, w) | Val::Unknown { why: w, .. } => w.clone(),
            Val::List(l) => {
                let mut whys: Vec<Why> = l.items.iter().map(Val::why).collect();
                whys.extend(l.more.clone());
                Why::all(whys)
            }
            _ => Why::Nothing,
        }
    }

    /// What it is when it may be this or that, for `why`.
    pub fn or(self, other: Val<'p>, why: Why) -> Val<'p> {
        let same = match (&self, &other) {
            (Val::Num(a, x), Val::Num(b, y)) => {
                let why = why.and(x).and(y);
                return Val::within(a.hull(*b), why);
            }
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Text(a), Val::Text(b)) | (Val::Time(a), Val::Time(b)) => a == b,
            (Val::Literal(a), Val::Literal(b)) => a == b,
            (Val::Object(a), Val::Object(b)) => a == b,
            (Val::Absent, Val::Absent) => true,
            _ => false,
        };
        if same {
            return self;
        }
        let may = |v: &Val<'_>| matches!(v, Val::Absent | Val::Unknown { absent: true, .. });
        Val::Unknown {
            absent: may(&self) || may(&other),
            why: why.and(&self.why()).and(&other.why()),
        }
    }
}

pub fn is_number(t: &TypeRef) -> bool {
    matches!(
        t,
        TypeRef::PrimTypeRef {
            prim: PrimType::Int | PrimType::Decimal
        }
    )
}

/// The numbers an attribute, or an item of its list, may be, in its unit.
pub fn bounds(a: &Attribute) -> Span {
    let Some(r) = &a.range else {
        return Span::ANY;
    };
    let k = r.decimals.or(a.decimals).unwrap_or(0);
    Span::from(
        r.has_min().then(|| Rat::counts(r.min, k)).flatten(),
        r.has_max().then(|| Rat::counts(r.max, k)).flatten(),
    )
}
