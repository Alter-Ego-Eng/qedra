//! Lists that may hold more than is known: what they count, sum and hold,
//! and the conditions asked of their elements.

use std::collections::HashSet;
use std::rc::Rc;

use qed_model::ir::{Collected, Expr, ListEnd};
use qed_model::units::Declared as _;

use crate::compare::{equal, key};
use crate::eval::{Bound, Each, Env, Eval, Out, Range, Truth};
use crate::number::{Rat, Span};
use crate::value::{List, Val, Why, bounds, is_number};

impl<'p> Eval<'_, 'p> {
    pub(crate) fn list(&self, v: Val<'p>) -> Out<Rc<List<'p>>> {
        match v {
            Val::List(l) => {
                self.step(l.items.len())?;
                Ok(l)
            }
            v => Ok(Rc::new(List {
                items: Vec::new(),
                more: Some(v.why()),
                least: None,
                most: None,
            })),
        }
    }

    pub(crate) fn list_of(&self, id: &str) -> Out<Rc<List<'p>>> {
        self.list(self.attribute(self.at, id))
    }

    pub(crate) fn count(&self, v: Val<'p>) -> Val<'p> {
        let Val::List(l) = v else {
            return match v {
                Val::Absent => Val::number(Rat::ZERO),
                v => Val::Num(Span::from(Some(Rat::ZERO), None), v.why()),
            };
        };
        let n = l.items.len() as i64;
        match &l.more {
            None => Val::number(Rat::int(n)),
            Some(why) => Val::within(
                Span::from(
                    Some(Rat::int(n.max(l.least.unwrap_or(0)))),
                    l.most.map(Rat::int),
                ),
                why.clone(),
            ),
        }
    }

    /// The sum of what more items there may be, each within a span.
    pub(crate) fn rest(&self, l: &List<'p>, each: Span) -> Option<Span> {
        let n = l.items.len() as i64;
        let count = Span::from(
            Some(Rat::int((l.least.unwrap_or(0) - n).max(0))),
            l.most.map(|m| Rat::int((m - n).max(0))),
        );
        count.mul(each)
    }

    pub(crate) fn total(&self, items: impl Iterator<Item = Val<'p>>) -> Val<'p> {
        let (mut sum, mut whys) = (Some(Span::at(Rat::ZERO)), Vec::new());
        for v in items {
            match v {
                Val::Num(s, why) => {
                    sum = sum.and_then(|t| t.add(s));
                    whys.push(why);
                }
                Val::Absent => return Val::Absent,
                v => {
                    sum = Some(Span::ANY);
                    whys.push(v.why());
                }
            }
        }
        self.number(sum, Why::all(whys))
    }

    pub(crate) fn sum(&self, id: &str) -> Out<Val<'p>> {
        let l = self.list_of(id)?;
        let known = self.total(l.items.iter().cloned());
        Ok(match &l.more {
            None => known,
            Some(why) => {
                let one = self.world.program.attribute(id).map_or(Span::ANY, bounds);
                let rest = self.number(self.rest(&l, one), why.clone());
                self.both(known, rest, Span::add)
            }
        })
    }

    pub(crate) fn extreme(&self, id: &'p str, largest: bool, empty: i64) -> Out<Val<'p>> {
        let l = self.list_of(id)?;
        let a = self.world.program.attribute(id);
        let decimals = a.and_then(|a| a.decimals).unwrap_or(0);
        let mut out: Option<(Span, Vec<Why>)> = None;
        for v in &l.items {
            let (s, why) = match v {
                Val::Num(s, why) => (*s, why.clone()),
                v => (Span::ANY, v.why()),
            };
            out = Some(match out {
                None => (s, vec![why]),
                Some((t, mut whys)) => {
                    whys.push(why);
                    (t.extreme(s, largest), whys)
                }
            });
        }
        if let Some(why) = &l.more {
            // One more, or none: of an empty list, the end of its range.
            let one = a.map_or(Span::ANY, bounds);
            out = Some(match out {
                None => (one, vec![why.clone()]),
                Some((t, mut whys)) => {
                    whys.push(why.clone());
                    (t.hull(t.extreme(one, largest)), whys)
                }
            });
        }
        Ok(match out {
            None => self.number(Rat::counts(empty, decimals).map(Span::at), Why::Nothing),
            Some((s, whys)) => Val::within(s, Why::all(whys)),
        })
    }

    pub(crate) fn end_of(&self, id: &'p str, which: &ListEnd) -> Out<Val<'p>> {
        let l = self.list_of(id)?;
        if let Some(why) = &l.more {
            // Which item is the first is not known.
            return Ok(match self.world.program.attribute(id) {
                Some(a) if is_number(&a.r#type) => Val::within(bounds(a), why.clone()),
                _ => Val::Unknown {
                    why: why.clone(),
                    absent: false,
                },
            });
        }
        let item = match which {
            ListEnd::First => l.items.first(),
            ListEnd::Last => l.items.last(),
        };
        Ok(item
            .cloned()
            .unwrap_or_else(|| self.nothing("the first or the last of an empty list")))
    }

    /// One element of a list attribute of which nothing is known.
    pub(crate) fn any_of(&self, id: &str, why: &Why) -> Val<'p> {
        match self.world.program.attribute(id) {
            Some(a) if is_number(&a.r#type) => Val::within(bounds(a), why.clone()),
            _ => Val::Unknown {
                why: why.clone(),
                absent: false,
            },
        }
    }

    /// The elements of a list attribute, each bound to a name.
    pub(crate) fn over_attribute(
        &self,
        var: &'p str,
        id: &'p str,
        l: &Rc<List<'p>>,
    ) -> Elements<'p> {
        let a = self.world.program.attribute(id);
        let bind = |val, place| Bound {
            name: var,
            val,
            unit: a.and_then(|a| a.unit.as_ref()),
            mark: a.and_then(|a| a.sensitivity.as_ref()),
            place,
        };
        Elements {
            items: l
                .items
                .iter()
                .enumerate()
                .map(|(i, v)| bind(v.clone(), Some(i + 1)))
                .collect(),
            more: l
                .more
                .as_ref()
                .map(|w| (w.clone(), bind(self.any_of(id, w), None))),
            list: l.clone(),
        }
    }

    pub(crate) fn over_end(&self, var: &'p str, id: &'p str, v: Val<'p>) -> Elements<'p> {
        let l = match v {
            Val::List(l) => l,
            Val::Object(_) => Rc::new(List {
                items: vec![v],
                more: None,
                least: None,
                most: None,
            }),
            Val::Absent => Rc::new(List {
                items: Vec::new(),
                more: None,
                least: None,
                most: None,
            }),
            v => Rc::new(List {
                items: Vec::new(),
                more: Some(v.why()),
                least: None,
                most: None,
            }),
        };
        self.over_attribute(var, id, &l)
    }

    pub(crate) fn accumulate(
        &self,
        env: &mut Env<'p>,
        each: Elements<'p>,
        value: &'p Expr,
    ) -> Out<Val<'p>> {
        let mut parts = Vec::new();
        self.step(each.items.len())?;
        for b in each.items {
            env.push(b);
            let v = self.eval(env, value);
            env.pop();
            parts.push(v?);
        }
        let known = self.total(parts.into_iter());
        let Some((why, b)) = each.more else {
            return Ok(known);
        };
        env.push(b);
        let one = self.eval(env, value);
        env.pop();
        let one = match one? {
            Val::Num(s, _) => s,
            _ => Span::ANY,
        };
        let rest = self.number(self.rest(&each.list, one), why);
        Ok(self.both(known, rest, Span::add))
    }

    /// What a quantifier ranges over; none for another expression.
    pub(crate) fn range(&self, env: &mut Env<'p>, e: &'p Expr) -> Out<Option<Range<'p>>> {
        let whole = |all: bool, el: Elements<'p>, body: &'p Expr| {
            Range::Each(Each {
                all,
                items: el.items.into_iter().map(|b| vec![b]).collect(),
                more: el.more.map(|(w, b)| (w, Some(vec![b]))),
                body,
            })
        };
        Ok(Some(match e {
            Expr::Exists { var, list, body } => {
                let l = self.list_of(list)?;
                whole(false, self.over_attribute(var, list, &l), body)
            }
            Expr::ForAll { var, list, body } => {
                let l = self.list_of(list)?;
                whole(true, self.over_attribute(var, list, &l), body)
            }
            Expr::LinkedEach {
                all,
                var,
                end,
                body,
            } => {
                let el = self.over_end(var, end, self.end(self.at, end));
                self.step(el.items.len())?;
                whole(*all, el, body)
            }
            Expr::ElementsOf {
                all,
                var,
                object,
                list,
                body,
            } => match self.eval(env, object)? {
                Val::Object(o) => {
                    let l = self.list(self.attribute(o, list))?;
                    whole(*all, self.over_attribute(var, list, &l), body)
                }
                Val::Absent => Range::Absent,
                v => Range::Unknown(v.why()),
            },
            Expr::Parts {
                all,
                var,
                object,
                body,
            } => match self.eval(env, object)? {
                Val::Object(o) => {
                    let (parts, more) = self.parts(o)?;
                    Range::Each(Each {
                        all: *all,
                        items: parts
                            .into_iter()
                            .enumerate()
                            .map(|(i, p)| {
                                vec![Bound {
                                    name: var,
                                    val: Val::Object(p),
                                    unit: None,
                                    mark: None,
                                    place: Some(i + 1),
                                }]
                            })
                            .collect(),
                        more: more.map(|w| (w, None)),
                        body,
                    })
                }
                Val::Absent => Range::Absent,
                v => Range::Unknown(v.why()),
            },
            Expr::Consecutive {
                var,
                next,
                list,
                body,
            } => {
                let l = self.list_of(list)?;
                let first = self.over_attribute(var, list, &l);
                let second = self.over_attribute(next, list, &l);
                // Which follows which is not known of a list that may hold
                // more: nothing is asked of its items.
                let items = if l.more.is_some() {
                    Vec::new()
                } else {
                    first
                        .items
                        .into_iter()
                        .zip(second.items.into_iter().skip(1))
                        .map(|(a, b)| vec![a, b])
                        .collect()
                };
                Range::Each(Each {
                    all: true,
                    items,
                    more: l.more.clone().map(|w| (w, None)),
                    body,
                })
            }
            Expr::EachWord {
                all,
                var,
                text,
                body,
            } => match self.eval(env, text)? {
                Val::Text(t) => {
                    self.step(t.len() / 16)?;
                    let words = t.split(' ').filter(|w| !w.is_empty()).enumerate();
                    let mark = self.mark_of(env, text);
                    let items: Vec<Env<'p>> = words
                        .map(|(i, w)| {
                            vec![Bound {
                                name: var,
                                val: Val::Text(w.into()),
                                unit: None,
                                mark,
                                place: Some(i + 1),
                            }]
                        })
                        .collect();
                    self.step(items.len())?;
                    Range::Each(Each {
                        all: *all,
                        items,
                        more: None,
                        body,
                    })
                }
                Val::Absent => Range::Absent,
                v => Range::Unknown(v.why()),
            },
            _ => return Ok(None),
        }))
    }

    pub(crate) fn quantified(&self, env: &mut Env<'p>, e: &'p Expr) -> Out<Truth> {
        let each = match self.range(env, e)? {
            Some(Range::Each(each)) => each,
            Some(Range::Unknown(why)) => return Ok(Truth::Maybe(why)),
            // As any condition that reads a value that is absent.
            Some(Range::Absent) | None => return Ok(Truth::No),
        };
        // One that does not hold settles `each`; one that holds, `there is`.
        let settles = !each.all;
        let mut whys = Vec::new();
        for names in each.items {
            match self.under(env, names, each.body)? {
                Truth::Maybe(why) => whys.push(why),
                t if t.is(settles) => return Ok(t),
                _ => {}
            }
        }
        if let Some((why, one)) = each.more {
            // More items change nothing when none could settle it.
            let could = match one {
                Some(names) => !self.under(env, names, each.body)?.is(!settles),
                None => true,
            };
            if could {
                whys.push(why);
            }
        }
        Ok(if whys.is_empty() {
            Truth::of(!settles)
        } else {
            Truth::Maybe(Why::all(whys))
        })
    }

    /// A condition with more names in scope.
    pub(crate) fn under(&self, env: &mut Env<'p>, names: Env<'p>, body: &'p Expr) -> Out<Truth> {
        let before = env.len();
        env.extend(names);
        let t = self.truth(env, body);
        env.truncate(before);
        t
    }

    /// The objects of the same kind that an object directly contains.
    pub(crate) fn parts(&self, o: usize) -> Out<(Vec<usize>, Option<Why>)> {
        let program = self.world.program;
        let root = |c: usize| program.lineage(c).last().copied();
        let mine = root(self.world.objects[o].class);
        let (mut out, mut whys) = (Vec::new(), Vec::new());
        for c in program.lineage(self.world.objects[o].class).iter().rev() {
            for a in &program.class(*c).attrs {
                let of = crate::program::class_of(&a.r#type).and_then(|t| program.class_at(t));
                if a.kind != qed_model::ir::AttrKind::Value || of.and_then(root) != mine {
                    continue;
                }
                match self.attribute(o, &a.id) {
                    Val::Object(p) => out.push(p),
                    Val::Absent => {}
                    Val::List(l) => {
                        self.step(l.items.len())?;
                        for v in &l.items {
                            match v {
                                Val::Object(p) => out.push(*p),
                                v => whys.push(v.why()),
                            }
                        }
                        whys.extend(l.more.clone());
                    }
                    v => whys.push(v.why()),
                }
            }
        }
        let more = (!whys.is_empty()).then(|| Why::all(whys));
        Ok((out, more))
    }

    /// Two elements of a list that have the same key.
    pub(crate) fn pair(
        &self,
        env: &mut Env<'p>,
        var: &'p str,
        other: &'p str,
        list: &'p str,
        filter: &'p Expr,
        same: &'p Expr,
    ) -> Out<Pair<'p>> {
        let l = self.list_of(list)?;
        let first = self.over_attribute(var, list, &l);
        let second = self.over_attribute(other, list, &l);
        let mut kept = Vec::new();
        for (a, b) in first.items.into_iter().zip(second.items) {
            match self.under(env, vec![a.clone()], filter)? {
                Truth::No => {}
                Truth::Yes => kept.push((a, b, Why::Nothing)),
                Truth::Maybe(why) => kept.push((a, b, why)),
            }
        }
        let mut whys = Vec::new();
        for (i, (a, _, wa)) in kept.iter().enumerate() {
            for (_, b, wb) in &kept[i + 1..] {
                match self.under(env, vec![a.clone(), b.clone()], same)? {
                    Truth::No => {}
                    Truth::Yes if wa.is_nothing() && wb.is_nothing() => {
                        return Ok(Pair::Same(Box::new([a.clone(), b.clone()])));
                    }
                    Truth::Yes => whys.push(wa.and(wb)),
                    Truth::Maybe(why) => whys.push(why.and(wa).and(wb)),
                }
            }
        }
        whys.extend(l.more.clone());
        Ok(if whys.is_empty() {
            Pair::None
        } else {
            Pair::Maybe(Why::all(whys))
        })
    }

    /// The values walked to from an object, and why there may be others.
    pub(crate) fn collect(&self, o: usize, part: &Collected) -> Out<(Vec<Val<'p>>, Vec<Why>)> {
        let (mut at, mut whys) = (vec![Val::Object(o)], Vec::new());
        for id in part.path.iter().chain(&part.key) {
            let mut next = Vec::new();
            for v in at {
                let Val::Object(o) = v else {
                    whys.push(v.why());
                    continue;
                };
                self.step(1)?;
                match self.attribute(o, id) {
                    Val::List(l) => {
                        self.step(l.items.len())?;
                        next.extend(l.items.iter().cloned());
                        whys.extend(l.more.clone());
                    }
                    Val::Absent => {}
                    v => next.push(v),
                }
            }
            at = next;
        }
        Ok((at, whys))
    }

    pub(crate) fn all_distinct(&self, parts: &[Collected]) -> Out<Val<'p>> {
        let (mut seen, mut whys) = (HashSet::new(), Vec::new());
        for part in parts {
            let (values, more) = self.collect(self.at, part)?;
            whys.extend(more);
            for v in values {
                match key(&v) {
                    Some(k) if !seen.insert(k.clone()) => return Ok(Val::Bool(false)),
                    Some(_) => {}
                    None => whys.push(v.why()),
                }
            }
        }
        Ok(decided(true, whys))
    }

    pub(crate) fn one_of(
        &self,
        v: &Val<'p>,
        object: &Val<'p>,
        parts: &[Collected],
    ) -> Out<Val<'p>> {
        let o = match (v, object) {
            (Val::Absent, _) | (_, Val::Absent) => return Ok(Val::Bool(false)),
            (_, Val::Object(o)) => *o,
            (v, o) => {
                return Ok(Val::Unknown {
                    why: v.why().and(&o.why()),
                    absent: false,
                });
            }
        };
        let mut whys = Vec::new();
        for part in parts {
            let (values, more) = self.collect(o, part)?;
            whys.extend(more);
            for x in values {
                match equal(v, &x) {
                    Truth::Yes => return Ok(Val::Bool(true)),
                    Truth::No => {}
                    Truth::Maybe(why) => whys.push(why),
                }
            }
        }
        Ok(decided(false, whys))
    }

    pub(crate) fn reachable(
        &self,
        value: &Val<'p>,
        origin: Val<'p>,
        edges: &str,
        source: &str,
        target: &str,
    ) -> Out<Val<'p>> {
        let l = self.list_of(edges)?;
        let mut whys: Vec<Why> = l.more.iter().cloned().collect();
        let mut left = Vec::new();
        for v in &l.items {
            match v {
                Val::Object(o) => {
                    left.push((self.attribute(*o, source), self.attribute(*o, target)));
                }
                v => whys.push(v.why()),
            }
        }
        let mut reached = vec![origin];
        let mut done = 0;
        while let Some(from) = reached.get(done).cloned() {
            done += 1;
            match equal(value, &from) {
                Truth::Yes => return Ok(Val::Bool(true)),
                Truth::No => {}
                Truth::Maybe(why) => whys.push(why),
            }
            self.step(left.len())?;
            left.retain(|(s, t)| match equal(s, &from) {
                Truth::Yes => {
                    reached.push(t.clone());
                    false
                }
                Truth::No => true,
                Truth::Maybe(why) => {
                    whys.push(why);
                    true
                }
            });
        }
        Ok(decided(false, whys))
    }
}

/// The elements of a list, each bound to a name, and one of those there may
/// be more.
pub(crate) struct Elements<'p> {
    items: Vec<Bound<'p>>,
    more: Option<(Why, Bound<'p>)>,
    list: Rc<List<'p>>,
}

/// What a search for two of the same finds.
pub(crate) enum Pair<'p> {
    None,
    Same(Box<[Bound<'p>; 2]>),
    Maybe(Why),
}

fn decided<'p>(b: bool, whys: Vec<Why>) -> Val<'p> {
    if whys.is_empty() {
        Val::Bool(b)
    } else {
        Val::Unknown {
            why: Why::all(whys),
            absent: false,
        }
    }
}
