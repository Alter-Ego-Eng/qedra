//! Queries, and the list expressions they share with conditions (`each … of …
//! such that …`, `the distinct …`, quantifiers).

use super::*;

impl Resolver {
    /// `there is a VAR of the LIST such that BODY`, `for each VAR of the LIST,
    /// BODY`: the element is named in the body like a parameter, with the
    /// list's type, range and length.
    /// A query: a finder (`each Order such that …`), its condition read on
    /// each stored object of the class as a rule is; or the elements of a
    /// list of a class (`for a Sampler: each reading of the readings such
    /// that …`), the element read like a parameter.
    pub(super) fn query(&self, model: &Model, q: &syntax::QueryDecl) -> Option<Query> {
        let name = self.ok(self.name(&q.name))?;
        let id = format!("query.{name}");
        let mut params: Vec<Parameter> = Vec::new();
        for p in &q.params {
            let x = self.ok(self.param(p))?;
            if params.iter().any(|o| o.name == x.name) {
                self.note(Error::at(p.name.pos, "parameter declared twice"));
                return None;
            }
            params.push(x);
        }
        let mut query = Query {
            page: q.page,
            joined: None,
            id,
            name,
            context: None,
            params,
            element: None,
            selects: None,
            follows: None,
            list: None,
            condition: None,
            projection: None,
            distinct: q.distinct,
            ordering: None,
            description: q.description.clone(),
        };
        let class;
        let mut scope_params = query.params.clone();
        match (&q.selects, &q.element, &q.list) {
            (Some(c), _, _) => {
                match (&q.context, &q.follows) {
                    (Some(ctx), None) => {
                        self.note(Error::at(
                            ctx.pos,
                            "a finder (\"each Order\") selects stored objects: it is not for a class",
                        ));
                        return None;
                    }
                    (None, Some(end)) => {
                        self.note(Error::at(
                            end.pos,
                            "a query that follows an association starts from an object: \"Query NAME for a CLASS\"",
                        ));
                        return None;
                    }
                    (Some(ctx), Some(_)) if ctx.text != c.text => {
                        self.note(Error::at(
                            c.pos,
                            format!(
                                "the query follows an association from a {}: it reaches {} objects, so write \"each {}\"",
                                ctx.text, ctx.text, ctx.text
                            ),
                        ));
                        return None;
                    }
                    _ => {}
                }
                class = self.ok(self.class_index(c))?;
                query.selects = Some(c.text.clone());
                if let Some(end) = &q.follows {
                    query.context = Some(c.text.clone());
                    query.follows = Some(self.ok(self.followed_end(model, &c.text, end))?);
                }
                if let Some(p) = &q.projection {
                    let n = self.ok(self.name(p))?;
                    match self.find_attr(model, Some(class), &n) {
                        Some(a) if a.multiplicity.upper == Some(1) => {
                            query.projection = Some(a.id.clone());
                        }
                        _ => {
                            let single: Vec<String> = self
                                .attr_names(model, Some(class), false)
                                .into_iter()
                                .filter(|w| !self.attr_names(model, Some(class), true).contains(w))
                                .collect();
                            self.note(
                                self.missing_attr(
                                    model,
                                    Some(class),
                                    &n,
                                    Error::at(
                                        p.pos,
                                        format!(
                                            "{} has no single-valued attribute \"{}\"",
                                            c.text,
                                            p.words.join(" ")
                                        ),
                                    )
                                    .about(p.words.join(" "), single),
                                ),
                            );
                            return None;
                        }
                    }
                }
            }
            (None, Some(element), Some(list)) => {
                let Some(ctx) = &q.context else {
                    self.note(Error::at(
                        list.pos,
                        "a query of a list says whose list it reads: \"Query NAME for a CLASS\"",
                    ));
                    return None;
                };
                class = self.ok(self.class_index(ctx))?;
                if let Some(p) = &q.projection {
                    self.note(Error::at(
                        p.pos,
                        "the elements of a list are values: they have no attributes",
                    ));
                    return None;
                }
                query.context = Some(ctx.text.clone());
                let scope = Scope {
                    model,
                    class: Some(class),
                    params: &query.params,
                    post: false,
                    bound: None,
                };
                let attr = self.ok(self.list_attr(&scope, list))?;
                let v = self.ok(self.name(element))?;
                if query.params.iter().any(|p| p.name == v)
                    || self.find_attr(model, Some(class), &v).is_some()
                {
                    self.note(Error::at(
                        element.pos,
                        format!(
                            "\"{}\" already names an attribute or parameter: give the element another name",
                            element.words.join(" ")
                        ),
                    ));
                    return None;
                }
                scope_params.push(Parameter {
                    default_length: false,
                    named_kind: None,
                    sensitivity: None,
                    minimum_length: None,
                    fewest: None,
                    format: None,
                    decimals: None,
                    unit: None,
                    name: v.clone(),
                    r#type: attr.r#type.clone(),
                    range: attr.range.clone(),
                    length: attr.length,
                    capacity: None,
                });
                query.list = Some(attr.id.clone());
                query.element = Some(v);
            }
            _ => return None,
        }
        if let Some(c) = &q.condition {
            let scope = Scope {
                model,
                class: Some(class),
                params: &scope_params,
                post: false,
                bound: None,
            };
            query.condition = Some(self.ok(self.expr(&scope, c))?);
        }
        // The class of the answers: the selected one, or a list's.
        let answers = || {
            let of_list = query.list.as_ref().and_then(|l| {
                let mut attrs = model.classes.iter().flat_map(|c| &c.attrs);
                match &attrs.find(|a| &a.id == l)?.r#type {
                    TypeRef::ClassTypeRef { target } => Some(target.clone()),
                    _ => None,
                }
            });
            query.selects.clone().or(of_list)
        };
        if let Some(end) = &q.joined {
            query.joined = Some(self.ok(self.far_end(model, answers().as_deref(), end))?.0);
        }
        if let Some((key, descending)) = &q.ordering {
            let (key, end) = match &q.through {
                None => (self.ok(self.ordering_key(model, class, &query, key))?, None),
                Some(end) => {
                    let (id, at) = self.ok(self.far_end(model, answers().as_deref(), end))?;
                    let ci = self.classes.get(&at).copied();
                    let n = self.ok(self.name(key))?;
                    let Some(a) = self
                        .find_attr(model, ci, &n)
                        .filter(|a| a.multiplicity.upper == Some(1))
                    else {
                        self.note(
                            Error::at(
                                key.pos,
                                format!("{at} has no single attribute \"{}\"", key.words.join(" ")),
                            )
                            .about(key.words.join(" "), self.attr_names(model, ci, false)),
                        );
                        return None;
                    };
                    (Some(a.id.clone()), Some(id))
                }
            };
            query.ordering = Some(crate::ir::Ordering {
                key,
                descending: *descending,
                end,
            });
        }
        Some(query)
    }

    /// The key of `ordered by the KEY` (step 27): for stored objects, a
    /// single-valued integer, decimal or text attribute of their class (the
    /// projection itself with `distinct`); for a list, its element.
    fn ordering_key(
        &self,
        model: &Model,
        class: usize,
        query: &Query,
        key: &Name,
    ) -> Result<Option<String>, Error> {
        let n = self.name(key)?;
        let ordered = |t: &TypeRef| {
            matches!(
                t,
                TypeRef::PrimTypeRef {
                    prim: PrimType::Int
                        | PrimType::Decimal
                        | PrimType::String
                        | PrimType::Moment
                        | PrimType::Date
                }
            )
        };
        if let Some(e) = &query.element {
            if *e == n {
                return Ok(None);
            }
            // A list of objects: by an attribute of its elements' class.
            let element_class = query
                .list
                .as_ref()
                .and_then(|l| {
                    model
                        .classes
                        .iter()
                        .flat_map(|c| &c.attrs)
                        .find(|a| &a.id == l)
                })
                .and_then(|a| match &a.r#type {
                    TypeRef::ClassTypeRef { target } => self.classes.get(target).copied(),
                    _ => None,
                });
            if let Some(k) = element_class {
                if let Some(a) = self
                    .find_attr(model, Some(k), &n)
                    .filter(|a| a.multiplicity.upper == Some(1) && ordered(&a.r#type))
                {
                    return Ok(Some(a.id.clone()));
                }
                return Err(Error::at(
                    key.pos,
                    format!(
                        "{} has no single integer, decimal, text, moment or date attribute \"{}\" to order by",
                        model.classes[k].name,
                        key.words.join(" ")
                    ),
                ));
            }
            return Err(Error::at(
                key.pos,
                format!(
                    "the elements of a list are ordered by themselves: write \"ordered by the {}\"",
                    crate::tuml::names::words(e)
                ),
            ));
        }
        let Some(a) = self
            .find_attr(model, Some(class), &n)
            .filter(|a| a.multiplicity.upper == Some(1) && ordered(&a.r#type))
        else {
            return Err(Error::at(
                key.pos,
                format!(
                    "{} has no single integer, decimal, text, moment or date attribute \"{}\" to order by",
                    model.classes[class].name,
                    key.words.join(" ")
                ),
            ));
        };
        if query.distinct && query.projection.as_ref() != Some(&a.id) {
            return Err(Error::at(
                key.pos,
                "distinct values are ordered by themselves: order by the attribute they are made of",
            ));
        }
        Ok(Some(a.id.clone()))
    }

    /// `its run`, `of the run`: the end, away from the answers' class, of an
    /// association of two ends, and the class there.
    fn far_end(
        &self,
        model: &Model,
        class: Option<&str>,
        end: &Name,
    ) -> Result<(String, String), Error> {
        let n = self.name(end)?;
        let far: Vec<&crate::ir::AssociationEnd> = model
            .associations
            .iter()
            .filter_map(|a| match &a.ends[..] {
                [x, y] if Some(y.participant.as_str()) == class => Some(x),
                [x, y] if Some(x.participant.as_str()) == class => Some(y),
                _ => None,
            })
            .collect();
        if let Some(e) = far.iter().find(|e| e.name == n || e.synonyms.contains(&n)) {
            return Ok((e.id.clone(), e.participant.clone()));
        }
        let known: Vec<String> = far.iter().map(|e| words(&e.name)).collect();
        Err(Error::at(
            end.pos,
            format!(
                "\"{}\" is not the far end of an association of {}",
                end.words.join(" "),
                class.map_or("the answers, which are values".into(), |c| format!("a {c}"))
            ),
        )
        .about(end.words.join(" "), known))
    }

    /// The end followed by `each Part reachable through the components`: an
    /// end of an association whose ends are all of the class, so every
    /// object reached is again one of its objects.
    fn followed_end(&self, model: &Model, class: &str, end: &Name) -> Result<String, Error> {
        let n = self.name(end)?;
        let ok = |a: &&Association| a.ends.iter().all(|e| e.participant == class);
        if let Some(e) = model
            .associations
            .iter()
            .filter(ok)
            .flat_map(|a| a.ends.iter())
            .find(|e| e.name == n || e.synonyms.contains(&n))
        {
            return Ok(e.id.clone());
        }
        let known: Vec<String> = model
            .associations
            .iter()
            .filter(ok)
            .flat_map(|a| a.ends.iter())
            .map(|e| crate::tuml::names::words(&e.name))
            .collect();
        let reason = if known.is_empty() {
            format!(
                "no association relates a {class} with other {class} objects: declare one with two ends of class {class}"
            )
        } else {
            format!(
                "\"{}\" is not an end of an association of a {class} with itself; the ends are: {}",
                end.words.join(" "),
                known.join(", ")
            )
        };
        Err(Error::at(end.pos, reason).about(end.words.join(" "), known))
    }

    /// The class of an object read by `the X of …`: an element of a list of
    /// objects in a quantifier, or an attribute of a class type; references
    /// are not followed.
    pub(super) fn object_class(
        &self,
        scope: &Scope<'_>,
        name: &Name,
        object: &Expr,
    ) -> Result<String, Error> {
        let ty = match object {
            Expr::ParamRef { name } => scope
                .params
                .iter()
                .find(|p| &p.name == name)
                .map(|p| p.r#type.clone()),
            Expr::Linked { .. } | Expr::LinkedFrom { .. } => {
                crate::expr::type_of(scope.model, object)
            }
            Expr::AttrRef { attr } | Expr::Member { attr, .. } => scope
                .model
                .classes
                .iter()
                .flat_map(|c| &c.attrs)
                .find(|a| &a.id == attr)
                .map(crate::expr::read_type),
            _ => None,
        };
        if let Some(r) = references(object, scope) {
            return Err(Error::at(
                name.pos,
                format!(
                    "\"the {} of …\" follows {r}, a reference: a reference reads as the identifier of the object it names (compare it with \"the id of …\"); following it is navigation through associations, not generated yet",
                    name.words.join(" ")
                ),
            ));
        }
        match ty {
            Some(crate::ir::TypeRef::ClassTypeRef { target }) => Ok(target),
            _ => Err(Error::at(
                name.pos,
                format!(
                    "\"the {} of …\" reads an attribute of an object: what follows \"of\" is not one (only an element of a list of objects, or an attribute whose type is a class, has attributes)",
                    name.words.join(" ")
                ),
            )),
        }
    }

    /// `for each end of the ends of the association, …`: the variable, the
    /// list attribute of the object's class, the object and the condition.
    pub(super) fn quantified_of(
        &self,
        scope: &Scope<'_>,
        var: &Name,
        list: &Name,
        object: &syntax::Expr,
        body: &syntax::Expr,
    ) -> Result<(String, String, Expr, Expr), Error> {
        let object = self.expr(scope, object)?;
        let target = self.object_class(scope, list, &object)?;
        let class = self.classes.get(&target).copied();
        let n = self.name(list)?;
        // A list of a kind of the object's class (step 58).
        let own = match self.find_attr(scope.model, class, &n) {
            Some(a) => Some(a),
            None => self.kind_attr(scope.model, &target, &object, list)?,
        };
        let attr = own
            .filter(|a| a.multiplicity.upper != Some(1))
            .ok_or_else(|| {
                Error::at(
                    list.pos,
                    format!("{target} has no list \"{}\"", list.words.join(" ")),
                )
                .about(
                    list.words.join(" "),
                    self.attr_names(scope.model, class, true),
                )
            })?;
        let v = self.name(var)?;
        if scope.params.iter().any(|p| p.name == v)
            || self.find_attr(scope.model, scope.class, &v).is_some()
        {
            return Err(Error::at(
                var.pos,
                format!(
                    "\"{}\" already names an attribute or parameter: give the element another name",
                    var.words.join(" ")
                ),
            ));
        }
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
            r#type: crate::expr::read_type(attr),
            range: attr.range.clone(),
            length: attr.length,
            capacity: None,
        });
        let inner = Scope {
            model: scope.model,
            class: scope.class,
            params: &params,
            post: scope.post,
            bound: Some(var.clone()),
        };
        Ok((v, attr.id.clone(), object, self.expr(&inner, body)?))
    }

    /// Whether `the parts of the e` reads the parts of an object (step 35e):
    /// its class has no attribute named `parts`.
    pub(super) fn parts_of(&self, scope: &Scope<'_>, list: &Name, object: &syntax::Expr) -> bool {
        if list.words != ["parts"] {
            return false;
        }
        let Ok(object) = self.expr(scope, object) else {
            return false;
        };
        let Ok(target) = self.object_class(scope, list, &object) else {
            return false;
        };
        let class = self.classes.get(&target).copied();
        self.find_attr(scope.model, class, "parts").is_none()
    }

    /// `there is a part of the parts of the e such that …`: the element is
    /// an object of the class whose kinds contain one another (the
    /// superclass of the object's class, or that class).
    pub(super) fn parts(
        &self,
        scope: &Scope<'_>,
        var: &Name,
        object: &syntax::Expr,
        body: &syntax::Expr,
    ) -> Result<(String, Expr, Expr), Error> {
        let object = self.expr(scope, object)?;
        let target = self.object_class(scope, var, &object)?;
        let root = scope
            .model
            .classes
            .iter()
            .find(|c| c.id == target)
            .and_then(|c| c.superclass.clone())
            .unwrap_or(target);
        let v = self.name(var)?;
        if scope.params.iter().any(|p| p.name == v)
            || self.find_attr(scope.model, scope.class, &v).is_some()
        {
            return Err(Error::at(
                var.pos,
                format!(
                    "\"{}\" already names an attribute or parameter: give the element another name",
                    var.words.join(" ")
                ),
            ));
        }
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
            r#type: TypeRef::ClassTypeRef { target: root },
            range: None,
            length: None,
            capacity: None,
        });
        let inner = Scope {
            params: &params,
            bound: Some(var.clone()),
            ..scope.clone()
        };
        Ok((v, object, self.expr(&inner, body)?))
    }

    /// The one list of the object whose elements are of the class a
    /// singular names (`every state …`: the list of State, step 29e).
    pub(super) fn list_of<'m>(
        &self,
        scope: &Scope<'m>,
        var: &Name,
    ) -> Result<&'m Attribute, Error> {
        let class: String = var
            .words
            .iter()
            .map(|w| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
                    .unwrap_or_default()
            })
            .collect();
        let mut found = Vec::new();
        let mut cur = scope.class;
        while let Some(i) = cur {
            let c = &scope.model.classes[i];
            found.extend(c.attrs.iter().filter(|a| {
                a.multiplicity.upper != Some(1)
                    && matches!(&a.r#type, TypeRef::ClassTypeRef { target } if *target == class)
            }));
            cur = c
                .superclass
                .as_ref()
                .and_then(|s| self.classes.get(s).copied());
        }
        let singular = var.words.join(" ");
        match found.as_slice() {
            [one] => Ok(one),
            [] => Err(Error::at(
                var.pos,
                format!(
                    "no list here has elements of the class {class}: write \"for each {singular} of the LIST, …\""
                ),
            )),
            many => Err(Error::at(
                var.pos,
                format!(
                    "several lists have elements of the class {class} ({}): write \"for each {singular} of the LIST, …\"",
                    many.iter()
                        .map(|a| format!("the {}", words(&a.name)))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )),
        }
    }

    /// `no two states such that … have the same name`: the elements are
    /// named after their class (`the state`, and `the other state` for the
    /// second one), the keys compared with `is equal to` (31a).
    pub(super) fn distinct(
        &self,
        scope: &Scope<'_>,
        list: &Name,
        filter: Option<&syntax::Expr>,
        keys: &[Vec<Name>],
    ) -> Result<Expr, Error> {
        let attr = self.list_attr(scope, list)?;
        let TypeRef::ClassTypeRef { target } = &attr.r#type else {
            return Err(Error::at(
                list.pos,
                format!(
                    "\"no two {} have the same …\" compares objects, but the {} are values: write \"for each …\" instead",
                    list.words.join(" "),
                    list.words.join(" ")
                ),
            ));
        };
        let mut element = Vec::new();
        for ch in target.chars() {
            if ch.is_ascii_uppercase() || element.is_empty() {
                element.push(String::new());
            }
            element.last_mut().unwrap().push(ch.to_ascii_lowercase());
        }
        let var = Name {
            words: element.clone(),
            pos: list.pos,
        };
        let other_words: Vec<String> = std::iter::once("other".to_string())
            .chain(element)
            .collect();
        let v = self.name(&var)?;
        let o = camel(&other_words);
        for n in [&v, &o] {
            if scope.params.iter().any(|p| p.name == *n)
                || self.find_attr(scope.model, scope.class, n).is_some()
            {
                return Err(Error::at(
                    list.pos,
                    format!(
                        "\"{n}\" already names an attribute or parameter here, so the elements of the {} cannot be named",
                        list.words.join(" ")
                    ),
                ));
            }
        }
        let param = |name: &str| Parameter {
            default_length: false,
            named_kind: None,
            sensitivity: None,
            minimum_length: None,
            fewest: None,
            format: None,
            decimals: None,
            unit: None,
            name: name.to_string(),
            r#type: crate::expr::read_type(attr),
            range: attr.range.clone(),
            length: attr.length,
            capacity: None,
        };
        let mut params = scope.params.to_vec();
        params.push(param(&v));
        params.push(param(&o));
        let inner = Scope {
            model: scope.model,
            class: scope.class,
            params: &params,
            post: scope.post,
            bound: Some(var.clone()),
        };
        let filter = match filter {
            Some(f) => self.expr(&inner, f)?,
            None => Expr::BoolLit { value: true },
        };
        let mut same: Option<Expr> = None;
        for path in keys {
            let (last, outer) = path.split_last().expect("a key has a name");
            let mut e = syntax::Expr::Its(last.clone());
            for n in outer.iter().rev() {
                e = syntax::Expr::Member(n.clone(), Box::new(e));
            }
            let mine = self.expr(&inner, &e)?;
            let theirs = crate::expr::rename_param(&mine, &v, &o);
            let eq = Expr::Binary {
                op: BinaryOp::Eq,
                lhs: Box::new(mine),
                rhs: Box::new(theirs),
            };
            same = Some(match same {
                None => eq,
                Some(s) => Expr::Binary {
                    op: BinaryOp::And,
                    lhs: Box::new(s),
                    rhs: Box::new(eq),
                },
            });
        }
        Ok(Expr::Distinct {
            var: v,
            other: o,
            list: attr.id.clone(),
            filter: Box::new(filter),
            same: Box::new(same.expect("at least one key")),
        })
    }

    pub(super) fn quantified(
        &self,
        scope: &Scope<'_>,
        var: &Name,
        list: &Name,
        body: &syntax::Expr,
    ) -> Result<(String, String, Expr), Error> {
        let attr = if list.words.is_empty() {
            self.list_of(scope, var)?
        } else {
            self.list_attr(scope, list)?
        };
        let v = self.name(var)?;
        if scope.params.iter().any(|p| p.name == v)
            || self.find_attr(scope.model, scope.class, &v).is_some()
        {
            return Err(Error::at(
                var.pos,
                format!(
                    "\"{}\" already names an attribute or parameter: give the element another name",
                    var.words.join(" ")
                ),
            ));
        }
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
            r#type: crate::expr::read_type(attr),
            range: attr.range.clone(),
            length: attr.length,
            capacity: None,
        });
        let inner = Scope {
            model: scope.model,
            class: scope.class,
            params: &params,
            post: scope.post,
            bound: Some(var.clone()),
        };
        Ok((v, attr.id.clone(), self.expr(&inner, body)?))
    }

    /// `(starting at START, the VAR becomes STEP until CONDITION, at most N
    /// times)`: VAR, an integer, is named in the step and the condition.
    pub(super) fn repeat(
        &self,
        scope: &Scope<'_>,
        var: &Name,
        start: &syntax::Expr,
        step: &syntax::Expr,
        until: &syntax::Expr,
        rounds: i64,
    ) -> Result<Expr, Error> {
        if !(1..=MAX_ROUNDS).contains(&rounds) {
            return Err(Error::at(
                var.pos,
                format!(
                    "a value is computed in 1 to {MAX_ROUNDS} rounds, so that the gate can follow them; {rounds} is too many"
                ),
            ));
        }
        let start = self.expr(scope, start)?;
        let v = self.name(var)?;
        if scope.params.iter().any(|p| p.name == v)
            || self.find_attr(scope.model, scope.class, &v).is_some()
        {
            return Err(Error::at(
                var.pos,
                format!(
                    "\"{}\" already names an attribute or parameter: give the value computed another name",
                    var.words.join(" ")
                ),
            ));
        }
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
            r#type: TypeRef::PrimTypeRef {
                prim: crate::ir::PrimType::Int,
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
            bound: scope.bound.clone(),
        };
        let (step, until) = self.both(self.expr(&inner, step), self.expr(&inner, until))?;
        Ok(Expr::Repeat {
            var: v,
            start: Box::new(start),
            step: Box::new(step),
            stop: Box::new(until),
            rounds,
        })
    }
}

impl Resolver {
    /// `(the concatenation, for each character VAR at position INDEX of
    /// TEXT, of VALUE)` (step 35e): VAR a text, INDEX an integer, both
    /// read in VALUE only.
    pub(super) fn spell(
        &self,
        scope: &Scope<'_>,
        var: &Name,
        index: &Name,
        text: &syntax::Expr,
        value: &syntax::Expr,
    ) -> Result<Expr, Error> {
        let text = self.expr(scope, text)?;
        let (v, i) = (self.name(var)?, self.name(index)?);
        for (n, name) in [(var, &v), (index, &i)] {
            if scope.params.iter().any(|p| &p.name == name)
                || self.find_attr(scope.model, scope.class, name).is_some()
            {
                return Err(Error::at(
                    n.pos,
                    format!(
                        "\"{}\" already names an attribute or parameter: give the character or its position another name",
                        n.words.join(" ")
                    ),
                ));
            }
        }
        if v == i {
            return Err(Error::at(
                index.pos,
                "the character and its position need two names",
            ));
        }
        let mut params = scope.params.to_vec();
        for (name, prim) in [
            (&v, crate::ir::PrimType::String),
            (&i, crate::ir::PrimType::Int),
        ] {
            params.push(Parameter {
                default_length: false,
                named_kind: None,
                sensitivity: None,
                minimum_length: None,
                fewest: None,
                format: None,
                decimals: None,
                unit: None,
                name: name.clone(),
                r#type: TypeRef::PrimTypeRef { prim },
                range: None,
                length: None,
                capacity: None,
            });
        }
        let inner = Scope {
            model: scope.model,
            class: scope.class,
            params: &params,
            post: scope.post,
            bound: scope.bound.clone(),
        };
        let value = self.expr(&inner, value)?;
        Ok(Expr::Spell {
            var: v,
            index: i,
            text: Box::new(text),
            value: Box::new(value),
        })
    }
}

/// The most rounds a value may be computed in: the gate follows each.
pub const MAX_ROUNDS: i64 = 10_000;
