//! Conditions and values: names, literals, lists, comparisons and arithmetic,
//! resolved to IR expressions.

use super::*;

impl Resolver {
    pub(super) fn expr(&self, scope: &Scope<'_>, e: &syntax::Expr) -> Result<Expr, Error> {
        use syntax::Expr as S;
        Ok(match e {
            S::Number(n, pos) => number(n, false, *pos)?,
            // A number with its unit: a conversion of the number, by one,
            // which the unit gate reads as a value of that unit.
            S::Quantity(n, pos, phrase) => Expr::Convert {
                value: Box::new(number(n, false, *pos)?),
                unit: super::unit(Some(phrase))?.expect("a unit was written"),
                factor: 1,
            },
            S::Negative(inner) => match inner.as_ref() {
                S::Number(n, pos) => number(n, true, *pos)?,
                other => Expr::Unary {
                    op: UnaryOp::Neg,
                    operand: Box::new(self.expr(scope, other)?),
                },
            },
            S::Text(s) => Expr::StringLit { value: s.clone() },
            S::Bool(b) => Expr::BoolLit { value: *b },
            S::Upper(id) => self.enum_literal(id)?,
            S::The(name) => {
                let n = self.name(name)?;
                if scope.params.iter().any(|p| p.name == n) {
                    Expr::ParamRef { name: n }
                } else if let Some(attr) = self.find_attr(scope.model, scope.class, &n) {
                    Expr::AttrRef {
                        attr: attr.id.clone(),
                    }
                } else if let Some(d) = self.find_derived(scope.model, scope.class, &n) {
                    Expr::DerivedRef {
                        derived: d.id.clone(),
                    }
                } else if let Some(end) = scope
                    .class
                    .and_then(|c| crate::expr::far_end(scope.model, &scope.model.classes[c].id, &n))
                {
                    Expr::Linked {
                        end: single_end(end, name)?,
                    }
                } else if let Some(c) = scope.class {
                    return Err(self.missing_attr(
                        scope.model,
                        scope.class,
                        &n,
                        Error::at(
                            name.pos,
                            format!(
                                "{} has no attribute \"{}\"{}",
                                scope.model.classes[c].name,
                                name.words.join(" "),
                                if scope.params.is_empty() {
                                    ""
                                } else {
                                    " and the event has no such parameter"
                                }
                            ),
                        )
                        .about(
                            name.words.join(" "),
                            self.attr_names(scope.model, scope.class, false)
                                .into_iter()
                                .chain(scope.params.iter().map(|p| words(&p.name))),
                        ),
                    ));
                } else {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "the operation has no parameter \"{}\": its body sees only its parameters",
                            name.words.join(" ")
                        ),
                    )
                    .about(
                        name.words.join(" "),
                        scope.params.iter().map(|p| words(&p.name)),
                    ));
                }
            }
            S::Before(name) => {
                let n = self.name(name)?;
                if !scope.post {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "\"the {} before the event\" is read only after \"afterwards\": elsewhere every value is the one before the event",
                            name.words.join(" ")
                        ),
                    ));
                }
                match self.find_attr(scope.model, scope.class, &n) {
                    Some(attr) if attr.multiplicity.upper == Some(1) => Expr::Before {
                        attr: attr.id.clone(),
                    },
                    Some(_) => {
                        return Err(Error::at(
                            name.pos,
                            format!(
                                "\"{}\" is a list: only single attributes are read before the event",
                                name.words.join(" ")
                            ),
                        ));
                    }
                    None => {
                        return Err(Error::at(
                            name.pos,
                            format!(
                                "no attribute \"{}\" to read before the event",
                                name.words.join(" ")
                            ),
                        )
                        .about(
                            name.words.join(" "),
                            self.attr_names(scope.model, scope.class, false),
                        ));
                    }
                }
            }
            S::Not(inner) => Expr::Unary {
                op: UnaryOp::Not,
                operand: Box::new(self.expr(scope, inner)?),
            },
            S::Count(list) => match self.list_end(scope, list)? {
                Some(end) => Expr::LinkedCount { end },
                None => Expr::Count {
                    list: self.list_attr(scope, list)?.id.clone(),
                },
            },
            S::Sum(list) => Expr::Sum {
                list: self.list_attr(scope, list)?.id.clone(),
            },
            S::Member(name, object) => {
                let n = self.name(name)?;
                let object = self.expr(scope, object)?;
                let target = self.object_class(scope, name, &object)?;
                let class = self.classes.get(&target).copied();
                if self.find_attr(scope.model, class, &n).is_none()
                    && let Some(end) = crate::expr::far_end(scope.model, &target, &n)
                {
                    return Ok(Expr::LinkedFrom {
                        object: Box::new(object),
                        end: single_end(end, name)?,
                    });
                }
                // An attribute of a kind of the object's class (step 58).
                let own = self.find_attr(scope.model, class, &n);
                let own = match own {
                    Some(a) => Some(a),
                    None => self.kind_attr(scope.model, &target, &object, name)?,
                };
                let Some(attr) = own else {
                    return Err(self.missing_attr(
                        scope.model,
                        class,
                        &n,
                        Error::at(
                            name.pos,
                            format!("{} has no attribute \"{}\"", target, name.words.join(" ")),
                        )
                        .about(
                            name.words.join(" "),
                            self.attr_names(scope.model, class, false),
                        ),
                    ));
                };
                if attr.multiplicity.upper != Some(1) {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "the {} of {} is a list: lists of another object are not read yet (only its single values)",
                            name.words.join(" "),
                            target
                        ),
                    ));
                }
                Expr::Member {
                    object: Box::new(object),
                    attr: attr.id.clone(),
                }
            }
            S::Extreme(largest, list) => {
                let attr = self.list_attr(scope, list)?;
                let integer = matches!(
                    attr.r#type,
                    crate::ir::TypeRef::PrimTypeRef {
                        prim: crate::ir::PrimType::Int
                    }
                );
                let (Some(r), true) = (&attr.range, integer) else {
                    return Err(Error::at(
                        list.pos,
                        format!(
                            "the {} of a list needs integers with a range (\"list of at most 8 integer from 0 to 100\"): an empty list then has the lowest value of the range as its largest, the highest as its smallest",
                            if *largest { "largest" } else { "smallest" }
                        ),
                    ));
                };
                Expr::Extreme {
                    list: attr.id.clone(),
                    extremum: if *largest {
                        crate::ir::Extremum::Largest
                    } else {
                        crate::ir::Extremum::Smallest
                    },
                    empty: if *largest { r.min } else { r.max },
                }
            }
            S::EndOf(first, list) => {
                let end = if *first { "first" } else { "last" };
                // `the first of the pair`: an attribute `first` of an object,
                // when the name is no list attribute.
                let n = self.name(list)?;
                let is_list = self
                    .find_attr(scope.model, scope.class, &n)
                    .is_some_and(|a| a.multiplicity.upper != Some(1));
                if !is_list {
                    let member = S::Member(
                        Name {
                            words: vec![end.to_string()],
                            pos: list.pos,
                        },
                        Box::new(S::The(list.clone())),
                    );
                    return match self.expr(scope, &member) {
                        Ok(e) => Ok(e),
                        Err(member) => Err(self.list_attr(scope, list).err().unwrap_or(member)),
                    };
                }
                let attr = self.list_attr(scope, list)?;
                if matches!(attr.r#type, crate::ir::TypeRef::ClassTypeRef { .. }) {
                    return Err(Error::at(
                        list.pos,
                        format!(
                            "the {end} of a list of objects is not in the language yet: only lists of values (integers, texts, enumeration values) have a {end} element"
                        ),
                    ));
                }
                Expr::EndOf {
                    list: attr.id.clone(),
                    which: if *first {
                        crate::ir::ListEnd::First
                    } else {
                        crate::ir::ListEnd::Last
                    },
                }
            }
            S::Length(text) => {
                let inner = self.expr(scope, text)?;
                // `the length of the road`: an object's attribute `length`
                // when the object has one; otherwise the number of
                // characters of a text (what the printer writes back).
                let class = match &inner {
                    Expr::ParamRef { name } => scope
                        .params
                        .iter()
                        .find(|p| p.name == *name)
                        .map(|p| p.r#type.clone()),
                    other => crate::expr::type_of(scope.model, other),
                };
                let has_length = match &class {
                    Some(TypeRef::ClassTypeRef { target }) => self
                        .find_attr(scope.model, self.classes.get(target).copied(), "length")
                        .is_some(),
                    _ => false,
                };
                if has_length {
                    let name = Name {
                        words: vec!["length".to_string()],
                        pos: syntax_pos(text),
                    };
                    self.expr(scope, &S::Member(name, text.clone()))?
                } else {
                    Expr::Length {
                        text: Box::new(inner),
                    }
                }
            }
            S::Reachable(v, origin, edges, source, target) => {
                let (value, origin) = self.both(self.expr(scope, v), self.expr(scope, origin))?;
                let list = self.list_attr(scope, edges)?;
                let element = match (&list.kind, &list.r#type) {
                    (crate::ir::AttrKind::Value, crate::ir::TypeRef::ClassTypeRef { target }) => {
                        target.clone()
                    }
                    _ => {
                        return Err(Error::at(
                            edges.pos,
                            format!(
                                "the {} are not objects: reachability goes through a list of objects, each from one of its attributes to another",
                                edges.words.join(" ")
                            ),
                        ));
                    }
                };
                let class = self.classes.get(&element).copied();
                let end = |n: &Name| -> Result<&Attribute, Error> {
                    let w = self.name(n)?;
                    self.find_attr(scope.model, class, &w)
                        .filter(|a| a.multiplicity.upper == Some(1))
                        .ok_or_else(|| {
                            Error::at(
                                n.pos,
                                format!(
                                    "{element} has no single attribute \"{}\"",
                                    n.words.join(" ")
                                ),
                            )
                            .about(
                                n.words.join(" "),
                                self.attr_names(scope.model, class, false),
                            )
                        })
                };
                let (s, t) = (end(source)?, end(target)?);
                if crate::expr::read_type(s) != crate::expr::read_type(t) {
                    return Err(Error::at(
                        target.pos,
                        format!(
                            "the {} and the {} of {element} have different types: an edge goes from a value to a value of the same type",
                            source.words.join(" "),
                            target.words.join(" ")
                        ),
                    ));
                }
                Expr::Reachable {
                    value: Box::new(value),
                    origin: Box::new(origin),
                    edges: list.id.clone(),
                    source: s.id.clone(),
                    target: t.id.clone(),
                }
            }
            S::KindTest(value, kind) => self.kind_test(scope, value, kind)?,
            S::TextTest(text, shape) => Expr::TextTest {
                text: Box::new(self.expr(scope, text)?),
                shape: shape.clone(),
            },
            S::Presence(v, present) => {
                let value = self.expr(scope, v)?;
                let optional = crate::expr::is_optional(scope.model, &value);
                if !optional {
                    return Err(Error::at(
                        syntax_pos(v),
                        format!(
                            "only an optional value can be {}: declare it \"optional\", or remove the condition",
                            if *present { "present" } else { "absent" }
                        ),
                    ));
                }
                Expr::Presence {
                    value: Box::new(value),
                    present: *present,
                }
            }
            S::Contains(text, part) => {
                let (text, part) = self.both(self.expr(scope, text), self.expr(scope, part))?;
                Expr::Contains {
                    text: Box::new(text),
                    part: Box::new(part),
                }
            }
            S::ElementsOf(all, var, list, object, body) if self.parts_of(scope, list, object) => {
                let (var, object, body) = self.parts(scope, var, object, body)?;
                Expr::Parts {
                    all: *all,
                    var,
                    object: Box::new(object),
                    body: Box::new(body),
                }
            }
            S::ElementsOf(all, var, list, object, body) => {
                let (var, list, object, body) =
                    self.quantified_of(scope, var, list, object, body)?;
                Expr::ElementsOf {
                    all: *all,
                    var,
                    object: Box::new(object),
                    list,
                    body: Box::new(body),
                }
            }
            S::Distinct(list, filter, keys) => {
                self.distinct(scope, list, filter.as_deref(), keys)?
            }
            S::AreDistinct(value) => self.all_distinct(scope, value)?,
            S::IsOneOf(lhs, value, negated) => self.is_one_of(scope, lhs, value, *negated)?,
            // A formula (step 57): its parts are resolved as the words'.
            S::Formula(body) => Expr::Formula {
                body: Box::new(self.expr(scope, body)?),
            },
            S::Apply(function, args, _) => {
                let mut args = args
                    .iter()
                    .map(|a| self.expr(scope, a))
                    .collect::<Result<Vec<_>, _>>()?
                    .into_iter();
                Expr::Apply {
                    function: function.clone(),
                    argument: Box::new(args.next().expect("a function has an argument")),
                    others: args.collect(),
                }
            }
            S::Power(base, exponent, pos) => {
                if !matches!(base.as_ref(), S::Number(n, _) if n == "2") {
                    return Err(Error::at(
                        *pos,
                        "only powers of two are written: `2 to the power of …`",
                    ));
                }
                Expr::PowerOfTwo {
                    exponent: Box::new(self.expr(scope, exponent)?),
                }
            }
            S::Relative(head, rel) => self.relative(scope, head, rel)?,
            S::Each(all, var, rel, body) => self.each(scope, *all, var, rel, body)?,
            S::Convert(value, phrase) => {
                let value = self.expr(scope, value)?;
                let unit = super::unit(Some(phrase))?.expect("a unit was written");
                let factor = super::conversions::factor(scope, &value, &unit, phrase.pos)?;
                Expr::Convert {
                    value: Box::new(value),
                    unit,
                    factor,
                }
            }
            S::Empty(value, empty) => {
                // A list attribute: its number of elements; otherwise a text:
                // its length.
                let list = match value.as_ref() {
                    S::The(name) => {
                        let n = self.name(name)?;
                        self.find_attr(scope.model, scope.class, &n)
                            .filter(|a| a.multiplicity.upper != Some(1))
                            .filter(|_| !scope.params.iter().any(|p| p.name == n))
                            .map(|a| a.id.clone())
                    }
                    _ => None,
                };
                let measure = match list {
                    Some(list) => Expr::Count { list },
                    None => Expr::Length {
                        text: Box::new(self.expr(scope, value)?),
                    },
                };
                Expr::Binary {
                    op: if *empty { BinaryOp::Eq } else { BinaryOp::Gt },
                    lhs: Box::new(measure),
                    rhs: Box::new(Expr::IntLit { value: 0 }),
                }
            }
            S::Its(name) => match &scope.bound {
                Some(v) => {
                    self.expr(scope, &S::Member(name.clone(), Box::new(S::The(v.clone()))))?
                }
                None => self.expr(scope, &S::The(name.clone()))?,
            },
            S::Exists(var, list, body) | S::ForAll(var, list, body)
                if self.list_end(scope, list)?.is_some() =>
            {
                let end = self.list_end(scope, list)?.expect("tested");
                let (var, body) = self.linked_each(scope, var, &end, body)?;
                Expr::LinkedEach {
                    all: matches!(e, S::ForAll(..)),
                    var,
                    end,
                    body: Box::new(body),
                }
            }
            S::Exists(var, list, body) => {
                let (var, list, body) = self.quantified(scope, var, list, body)?;
                Expr::Exists {
                    var,
                    list,
                    body: Box::new(body),
                }
            }
            S::ForAll(var, list, body) => {
                let (var, list, body) = self.quantified(scope, var, list, body)?;
                Expr::ForAll {
                    var,
                    list,
                    body: Box::new(body),
                }
            }
            S::Invoke(name, args) => {
                let id = self.name(name)?;
                // Operations are read in order, so only those written before
                // this one are in the model yet: calls end. An operation
                // with a measure may call itself (step 35b).
                let this = self.recursive.borrow().clone().filter(|o| o.id == id);
                let Some(op) = scope
                    .model
                    .operations
                    .iter()
                    .find(|o| o.id == id)
                    .or(this.as_ref())
                else {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "there is no operation \"{}\" written before this value (an operation calls only those written before it, or itself when it states what decreases: \", decreasing the n:\")",
                            name.words.join(" ")
                        ),
                    )
                    .about(
                        name.words.join(" "),
                        scope.model.operations.iter().map(|o| words(&o.name)),
                    ));
                };
                if (op.cases.is_empty() && op.measure.is_none()) || op.refuses {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "\"{}\" {}: only an operation written in the model that always gives a result is a value; set an attribute to the result of this one in a transition instead",
                            name.words.join(" "),
                            if op.cases.is_empty() {
                                "is a bridge to a library"
                            } else {
                                "may refuse"
                            }
                        ),
                    ));
                }
                // An operation of a class is called by that class's elements.
                if let Some(c) = &op.context
                    && scope.class.map(|i| &scope.model.classes[i].id) != Some(c)
                {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "\"{}\" is an operation of {} {c}: only the rules, transitions, derived values and operations of {} {c} call it",
                            name.words.join(" "),
                            crate::tuml::print::article(c, false),
                            crate::tuml::print::article(c, false),
                        ),
                    ));
                }
                if args.len() != op.params.len() {
                    return Err(Error::at(
                        name.pos,
                        format!(
                            "\"{}\" takes {} values, given {}",
                            name.words.join(" "),
                            op.params.len(),
                            args.len()
                        ),
                    ));
                }
                let mut values = Vec::new();
                for a in args {
                    values.push(self.expr(scope, a)?);
                }
                Expr::Invoke {
                    operation: op.id.clone(),
                    args: values,
                }
            }
            // A sum over the objects of an end of an association (step 28d).
            S::Accumulate(var, list, value) if self.list_end(scope, list)?.is_some() => {
                let end = self.list_end(scope, list)?.expect("tested");
                let (var, value) = self.linked_each(scope, var, &end, value)?;
                Expr::LinkedSum {
                    var,
                    end,
                    value: Box::new(value),
                }
            }
            S::Accumulate(var, list, value) => {
                let (var, list, value) = self.quantified(scope, var, list, value)?;
                Expr::Accumulate {
                    var,
                    list,
                    value: Box::new(value),
                }
            }
            S::Concat(a, b) => {
                let (first, second) = self.both(self.expr(scope, a), self.expr(scope, b))?;
                Expr::Concat {
                    first: Box::new(first),
                    second: Box::new(second),
                }
            }
            S::Slice(text, start, end) => {
                let text = self.expr(scope, text)?;
                let (start, end) = self.both(self.expr(scope, start), self.expr(scope, end))?;
                Expr::Slice {
                    text: Box::new(text),
                    start: Box::new(start),
                    end: Box::new(end),
                }
            }
            S::Lowercase(text) => Expr::Lowercase {
                text: Box::new(self.expr(scope, text)?),
            },
            S::Spell(var, index, text, value) => self.spell(scope, var, index, text, value)?,
            S::Consecutive(var, next, list, body) => {
                self.consecutive(scope, var, next, list, body)?
            }
            S::EachWord(all, var, text, body) => self.each_word(scope, *all, var, text, body)?,
            S::Repeat(var, start, step, until, rounds) => {
                self.repeat(scope, var, start, step, until, *rounds)?
            }
            S::Choice(c, a, b) if super::kinds::tests_kind(c) => {
                // The condition first: the chosen value is read where the
                // kinds it tests hold, the other where they fail (step 58).
                let condition = self.expr(scope, c)?;
                let chosen = self.knowing(super::kinds::shown(&condition), || self.expr(scope, a));
                let other = self.knowing(super::kinds::shown_false(&condition), || {
                    self.expr(scope, b)
                });
                let (chosen, other) = self.both(chosen, other)?;
                Expr::Choice {
                    condition: Box::new(condition),
                    chosen: Box::new(chosen),
                    other: Box::new(other),
                }
            }
            S::Choice(c, a, b) => {
                // In the order they are written: the chosen value, its
                // condition, the other value.
                let (chosen, condition) = match self.both(self.expr(scope, a), self.expr(scope, c))
                {
                    Ok(p) => (Ok(p.0), p.1),
                    Err(e) => (Err(e), Expr::BoolLit { value: true }),
                };
                let (chosen, other) = self.both(chosen, self.expr(scope, b))?;
                Expr::Choice {
                    condition: Box::new(condition),
                    chosen: Box::new(chosen),
                    other: Box::new(other),
                }
            }
            S::Binary(op, l, r) => {
                // The right side of `and` is read where the left side
                // holds, that of `or` where it fails (step 58).
                let lhs = self.expr(scope, l);
                let facts = match (op, &lhs) {
                    (BinOp::And, Ok(x)) => super::kinds::shown(x),
                    (BinOp::Or, Ok(x)) => super::kinds::shown_false(x),
                    _ => Vec::new(),
                };
                let rhs = self.knowing(facts, || self.expr(scope, r));
                let (lhs, rhs) = self.both(lhs, rhs)?;
                Expr::Binary {
                    op: match op {
                        BinOp::Plus => BinaryOp::Add,
                        BinOp::Minus => BinaryOp::Sub,
                        BinOp::Times => BinaryOp::Mul,
                        BinOp::Eq => BinaryOp::Eq,
                        BinOp::Ne => BinaryOp::Ne,
                        BinOp::Gt => BinaryOp::Gt,
                        BinOp::Lt => BinaryOp::Lt,
                        BinOp::Ge => BinaryOp::Ge,
                        BinOp::Before => BinaryOp::Earlier,
                        BinOp::After => BinaryOp::Later,
                        BinOp::Le => BinaryOp::Le,
                        BinOp::And => BinaryOp::And,
                        BinOp::Or => BinaryOp::Or,
                        BinOp::Divide => BinaryOp::Div,
                        BinOp::Raise => BinaryOp::Pow,
                    },
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                }
            }
        })
    }

    /// Both operands, or a problem; when both have one, the first is noted
    /// and the second returned, so neither is lost.
    pub(super) fn both(
        &self,
        a: Result<Expr, Error>,
        b: Result<Expr, Error>,
    ) -> Result<(Expr, Expr), Error> {
        match (a, b) {
            (Ok(a), Ok(b)) => Ok((a, b)),
            (Err(a), Err(b)) => {
                self.note(a);
                Err(b)
            }
            (Err(e), _) | (_, Err(e)) => Err(e),
        }
    }
}

impl Resolver {
    pub(super) fn enum_literal(&self, id: &Ident) -> Result<Expr, Error> {
        // A value by its name, or by another name (step 37a).
        let owners: Vec<(&String, String)> = self
            .enums
            .iter()
            .filter_map(|(e, ls)| {
                if ls.contains(&id.text) {
                    Some((e, id.text.clone()))
                } else {
                    self.value_synonyms
                        .get(e)
                        .and_then(|m| m.get(&id.text))
                        .map(|v| (e, v.clone()))
                }
            })
            .collect();
        match owners.as_slice() {
            [(owner, value)] => Ok(Expr::EnumLit {
                literal: format!("{owner}.{value}"),
            }),
            [] => Err(Error::at(
                id.pos,
                format!("{} is not a value of any enumeration", id.text),
            )
            .about(&id.text, self.enums.values().flatten().cloned())),
            _ => Err(Error::at(
                id.pos,
                format!("{} is a value of several enumerations", id.text),
            )),
        }
    }

    /// An initial value: a literal (a number, text, true or false, or an
    /// enumeration value).
    pub(super) fn literal(&self, e: &syntax::Expr) -> Result<Expr, Error> {
        use syntax::Expr as S;
        match e {
            S::Number(n, pos) => number(n, false, *pos),
            S::Negative(inner) => match inner.as_ref() {
                S::Number(n, pos) => number(n, true, *pos),
                _ => Err(Error::at(Pos::default(), "an initial value is a literal")),
            },
            S::Text(s) => Ok(Expr::StringLit { value: s.clone() }),
            S::Bool(b) => Ok(Expr::BoolLit { value: *b }),
            S::Upper(id) => self.enum_literal(id),
            S::The(name) => Err(Error::at(
                name.pos,
                "an initial value is a literal, such as 0, \"text\", true or an enumeration value",
            )),
            _ => Err(Error::at(Pos::default(), "an initial value is a literal")),
        }
    }

    /// A list attribute named in a scope.
    /// The far end holding a list that `the orders` names, from this
    /// object, when no list attribute has that name (step 28d).
    pub(super) fn list_end(&self, scope: &Scope<'_>, name: &Name) -> Result<Option<String>, Error> {
        if name.words.is_empty() {
            return Ok(None);
        }
        let n = self.name(name)?;
        if self.find_attr(scope.model, scope.class, &n).is_some() {
            return Ok(None);
        }
        Ok(scope
            .class
            .and_then(|c| crate::expr::far_end(scope.model, &scope.model.classes[c].id, &n))
            .filter(|e| e.multiplicity.upper != Some(1))
            .map(|e| e.id.clone()))
    }

    /// `for each order of the orders, …`: the order names each object of
    /// the far end in the condition, as a parameter of its class.
    pub(super) fn linked_each(
        &self,
        scope: &Scope<'_>,
        var: &Name,
        end: &str,
        body: &syntax::Expr,
    ) -> Result<(String, Expr), Error> {
        let v = self.name(var)?;
        if scope.params.iter().any(|p| p.name == v)
            || self.find_attr(scope.model, scope.class, &v).is_some()
        {
            return Err(Error::at(
                var.pos,
                format!(
                    "\"{}\" already names an attribute or parameter: give the object another name",
                    var.words.join(" ")
                ),
            ));
        }
        let participant = scope
            .model
            .associations
            .iter()
            .flat_map(|a| &a.ends)
            .find(|e| e.id == end)
            .map(|e| e.participant.clone())
            .unwrap_or_default();
        let mut params = scope.params.to_vec();
        params.push(Parameter {
            default_length: false,
            named_kind: None,
            sensitivity: None,
            minimum_length: None,
            fewest: None,
            format: None,
            decimals: None,
            unit: None,
            name: v.clone(),
            r#type: crate::ir::TypeRef::ClassTypeRef {
                target: participant,
            },
            range: None,
            length: None,
            capacity: None,
        });
        let inner = Scope {
            model: scope.model,
            class: scope.class,
            params: &params,
            post: scope.post,
            bound: Some(var.clone()),
        };
        Ok((v, self.expr(&inner, body)?))
    }

    pub(super) fn list_attr<'m>(
        &self,
        scope: &Scope<'m>,
        name: &Name,
    ) -> Result<&'m Attribute, Error> {
        let n = self.name(name)?;
        let Some(attr) = self.find_attr(scope.model, scope.class, &n) else {
            let owner = match scope.class {
                Some(c) => scope.model.classes[c].name.clone(),
                None => "an operation".to_string(),
            };
            return Err(self.missing_attr(
                scope.model,
                scope.class,
                &n,
                Error::at(
                    name.pos,
                    format!("{owner} has no attribute \"{}\"", name.words.join(" ")),
                )
                .about(
                    name.words.join(" "),
                    self.attr_names(scope.model, scope.class, true),
                ),
            ));
        };
        if attr.multiplicity.upper == Some(1) {
            return Err(Error::at(
                name.pos,
                format!(
                    "the {} is not a list: only a list attribute (\"list of ...\") has elements",
                    name.words.join(" ")
                ),
            ));
        }
        Ok(attr)
    }
}

/// A far end read as one object: its end holds at most one (lists through
/// associations come later in step 28d). An end that may be empty is read
/// as an optional value: a comparison that reads it holds only when it is
/// present.
fn single_end(end: &crate::ir::AssociationEnd, name: &syntax::Name) -> Result<String, Error> {
    let association = end.id.split('.').next().unwrap_or_default();
    if end.multiplicity.upper != Some(1) {
        return Err(Error::at(
            name.pos,
            format!(
                "the {0} are a list of the association {association}: read it with \"the number of the {0}\", \"for each … of the {0}, …\" or \"there is … of the {0} such that …\"",
                name.words.join(" "),
            ),
        ));
    }
    Ok(end.id.clone())
}
