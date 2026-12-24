//! The rules of a metamodel as Lean propositions.

use super::*;

impl<'m> Meta<'m> {
    /// The rules of the metamodel as decidable propositions over its
    /// structures (roadmap, step 28b). A rule `for each V of the L, …` takes
    /// the element as a second argument, so that a check reports each
    /// failing element; `require` turns any of them into a checker with its
    /// soundness proof, and the gate's checkers keep their own messages.
    pub(super) fn lean_rules(&self) -> Result<String, CartridgeError> {
        let mut s = String::new();
        // Accessors for the attributes an abstract class gives its kinds.
        for c in &self.model.classes {
            let (fields, kinds) = self.given(c);
            for (i, f) in fields.iter().enumerate() {
                let id = lean_ident(&f.name);
                s.push_str(&format!(
                    "\n/-- The {} of every kind. -/\ndef {}.{id} : {} → {}\n",
                    qed_model::tuml::names::words(&f.name),
                    c.name,
                    c.name,
                    lean_type(f)
                ));
                let skipped = "_ ".repeat(i);
                for k in &kinds {
                    s.push_str(&format!(
                        "  | .{} {skipped}{id} .. => {id}\n",
                        lean_ident(k)
                    ));
                }
            }
        }
        for c in &self.model.classes {
            for r in &c.invariants {
                if s.is_empty() {
                    s.push_str("\n/-! ## Rules -/\n");
                }
                let sentence = qed_model::tuml::condition_text(&r.expr)
                    .map_err(|e| unsupported(&r.id, &e.to_string()))?;
                let mut doc = format!(
                    "Rule \"{}\": {sentence}.",
                    qed_model::tuml::names::words(&r.name)
                );
                if let Some(d) = &r.description {
                    doc.push_str("\n\n");
                    doc.push_str(d);
                }
                s.push('\n');
                s.push_str(&lean_doc(&Some(doc), ""));
                // A rule of a kind is a proposition about its union, true of
                // the other kinds.
                let kind = self.variant_of(c);
                let owner = kind
                    .as_ref()
                    .map_or(c.name.clone(), |(u, _, _)| u.name.clone());
                let name = format!("{owner}.{}", lean_ident(&last(&r.id)));
                // Leading `for each` quantifiers become arguments, so that a
                // check reports each element: over a list of the object, then
                // over lists of the elements already named.
                let mut binders = vec![("x".to_string(), owner.clone())];
                // The rule's parameters next (`with source (Model)`).
                for p in &r.params {
                    binders.push((lean_ident(&p.name), param_type(&p.r#type, false)));
                }
                let mut e = &r.expr;
                loop {
                    match e {
                        Expr::ForAll { var, list, body } if binders.len() == 1 + r.params.len() => {
                            let a = self.list_attr(c, list, &r.id)?;
                            binders.push((lean_ident(var), base_type(a, false)));
                            e = body;
                        }
                        Expr::ElementsOf {
                            all: true,
                            var,
                            object,
                            list,
                            body,
                        } if matches!(&**object, Expr::ParamRef { name }
                            if binders.iter().any(|(b, _)| *b == lean_ident(name))) =>
                        {
                            let a = self.any_list(list, &r.id)?;
                            binders.push((lean_ident(var), base_type(a, false)));
                            e = body;
                        }
                        _ => break,
                    }
                }
                let mut body = self.lean_expr(c, e, &r.id)?;
                if let Some((_, fields, kinds)) = &kind {
                    let named: Vec<String> = fields
                        .iter()
                        .map(|f| {
                            let v = lean_ident(&f.name);
                            let used = body.match_indices(v.as_str()).any(|(i, _)| {
                                let before = body[..i].chars().next_back();
                                let after = body[i + v.len()..].chars().next();
                                !before.is_some_and(|ch| {
                                    ch.is_alphanumeric() || ch == '_' || ch == '.' || ch == '"'
                                }) && !after.is_some_and(|ch| {
                                    ch.is_alphanumeric() || ch == '_' || ch == '"'
                                })
                            });
                            if used { v } else { "_".to_string() }
                        })
                        .collect();
                    let other = if *kinds > 1 { "\n  | _ => True" } else { "" };
                    body = format!(
                        "match x with\n  | .{} {} => {body}{other}",
                        lean_ident(&c.name),
                        named.join(" ")
                    );
                }
                // A binder only named to reach the next list is unused: `_`,
                // the owner too when the rule speaks only of an element.
                let used = |v: &str| {
                    body.match_indices(v).any(|(i, _)| {
                        let before = body[..i].chars().next_back();
                        let after = body[i + v.len()..].chars().next();
                        // Inside a text literal, `"x"` is no use of `x`.
                        !before.is_some_and(|ch| ch.is_alphanumeric() || ch == '_' || ch == '"')
                            && !after
                                .is_some_and(|ch| ch.is_alphanumeric() || ch == '_' || ch == '"')
                    })
                };
                let params: String = binders
                    .iter()
                    .map(|(v, t)| {
                        if used(v) {
                            format!("({v} : {t})")
                        } else {
                            format!("(_ : {t})")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let named: String = binders
                    .iter()
                    .map(|(v, t)| format!("({v} : {t})"))
                    .collect::<Vec<_>>()
                    .join(" ");
                let args: String = binders
                    .iter()
                    .map(|(v, _)| v.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                s.push_str(&format!("def {name} {params} : Prop :=\n  {body}\n\n"));
                let decide = if kind.is_some() {
                    "split <;> infer_instance"
                } else {
                    "infer_instance"
                };
                s.push_str(&format!(
                    "instance {named} : Decidable ({name} {args}) := by\n  unfold {name}; {decide}\n"
                ));
            }
        }
        Ok(s)
    }

    /// An attribute of the rule's object: `x.f` (through the accessor an
    /// abstract class gives its kinds), or, in a rule of a kind, the field
    /// its `match` binds.
    pub(super) fn ln_own(&self, c: &Class, a: &Attribute) -> String {
        if self.is_variant(c) {
            lean_ident(&a.name)
        } else {
            format!("x.{}", lean_ident(&a.name))
        }
    }

    pub(super) fn list_attr(
        &self,
        c: &'m Class,
        list: &str,
        rule: &str,
    ) -> Result<&'m Attribute, CartridgeError> {
        self.fields(c)
            .into_iter()
            .find(|a| a.id == list && a.multiplicity.upper.is_none())
            .ok_or_else(|| {
                unsupported(
                    rule,
                    "a quantifier over a list that is not one of the class's own",
                )
            })
    }

    /// A list attribute of any class of the metamodel, by id.
    pub(super) fn any_list(&self, id: &str, rule: &str) -> Result<&'m Attribute, CartridgeError> {
        self.model
            .classes
            .iter()
            .flat_map(|c| &c.attrs)
            .find(|a| a.id == id && a.multiplicity.upper.is_none())
            .ok_or_else(|| unsupported(rule, "a list that is not in the metamodel"))
    }

    /// An attribute read by a rule, by id: a single value, or an optional
    /// one (an `Option` in Lean, read only by comparisons and presence).
    pub(super) fn member_attr(
        &self,
        id: &str,
        rule: &str,
    ) -> Result<&'m Attribute, CartridgeError> {
        let a = self
            .any_attr(id)
            .ok_or_else(|| unsupported(rule, "an attribute that is not in the metamodel"))?;
        if a.multiplicity.upper != Some(1) {
            return Err(unsupported(
                rule,
                &format!("{}: a list is read only by quantifiers and counts", a.id),
            ));
        }
        Ok(a)
    }

    /// An attribute by id, of the metamodel or of a model it uses (a
    /// `Multiplicity` of `types.tuml` read from `qed.tuml`).
    pub(super) fn any_attr(&self, id: &str) -> Option<&'m Attribute> {
        let model: &'m Model = self.model;
        std::iter::once(model)
            .chain(self.used.iter())
            .flat_map(|m| &m.classes)
            .flat_map(|c| &c.attrs)
            .find(|a| a.id == id)
    }

    /// The parts of `are distinct`: the attributes walked and the key.
    #[allow(clippy::type_complexity)]
    pub(super) fn collected(
        &self,
        parts: &[qed_model::ir::Collected],
        rule: &str,
    ) -> Result<Vec<(Vec<&'m Attribute>, Option<&'m Attribute>)>, CartridgeError> {
        let find = |id: &str| {
            self.any_attr(id)
                .ok_or_else(|| unsupported(rule, "an attribute that is not in the metamodel"))
        };
        parts
            .iter()
            .map(|p| {
                if p.path.is_empty() {
                    return Err(unsupported(
                        rule,
                        "a part of \"are distinct\" walks no list",
                    ));
                }
                let path = p
                    .path
                    .iter()
                    .map(|a| find(a))
                    .collect::<Result<Vec<_>, _>>()?;
                let key = p.key.as_deref().map(find).transpose()?;
                Ok((path, key))
            })
            .collect()
    }

    /// Whether a value reads an optional attribute (an `Option` in Lean).
    pub(super) fn optional(&self, e: &Expr) -> bool {
        match e {
            Expr::AttrRef { attr } | Expr::Member { attr, .. } => self
                .any_attr(attr)
                .is_some_and(|a| a.multiplicity.lower == 0 && a.multiplicity.upper == Some(1)),
            _ => false,
        }
    }

    /// `(the X if the X is present, otherwise D)`: an optional value with a
    /// default, read as one value (Lean `getD`, Rust `unwrap_or`).
    pub(super) fn defaulted<'e>(&self, e: &'e Expr) -> Option<(&'e Expr, &'e Expr)> {
        match e {
            Expr::Choice {
                condition,
                chosen,
                other,
            } => match condition.as_ref() {
                Expr::Presence {
                    value,
                    present: true,
                } if value == chosen && self.optional(value) => Some((&**value, &**other)),
                _ => None,
            },
            _ => None,
        }
    }

    /// A value that is not optional, as a Lean term.
    pub(super) fn lean_plain(
        &self,
        c: &'m Class,
        e: &Expr,
        rule: &str,
    ) -> Result<String, CartridgeError> {
        if self.optional(e) {
            return Err(unsupported(
                rule,
                "an optional value is read only by a comparison or by \"is present\" / \"is absent\"",
            ));
        }
        self.lean_expr(c, e, rule)
    }

    /// A condition or value as a Lean term over the object `x`; every
    /// compound term is in parentheses.
    pub(super) fn lean_expr(
        &self,
        c: &'m Class,
        e: &Expr,
        rule: &str,
    ) -> Result<String, CartridgeError> {
        use qed_model::ir::{BinaryOp as B, UnaryOp as U};
        let go = |e: &Expr| self.lean_plain(c, e, rule);
        Ok(match e {
            Expr::BoolLit { value } => value.to_string(),
            Expr::IntLit { value } => format!("({value} : Int)"),
            Expr::StringLit { value } => lean_string(value),
            Expr::EnumLit { literal } => {
                let (e, l) = literal.rsplit_once('.').ok_or_else(|| {
                    unsupported(rule, "an enumeration value without its enumeration")
                })?;
                format!("{}.{}", last(e), lean_ident(l))
            }
            Expr::ParamRef { name } => lean_ident(name),
            Expr::AttrRef { attr } => {
                let a = self.member_attr(attr, rule)?;
                self.ln_own(c, a)
            }
            Expr::Member { object, attr } => {
                let a = self.member_attr(attr, rule)?;
                format!("{}.{}", go(object)?, lean_ident(&a.name))
            }
            Expr::Count { list } => {
                let a = self.list_attr(c, list, rule)?;
                format!("({}.size : Int)", self.ln_own(c, a))
            }
            Expr::Unary {
                op: U::Not,
                operand,
            } => format!("(¬ {})", go(operand)?),
            Expr::Unary {
                op: U::Neg,
                operand,
            } => format!("(- {})", go(operand)?),
            // A comparison with an optional value holds when the value is
            // present and compares so.
            Expr::Binary { op, lhs, rhs }
                if !matches!(op, B::And | B::Or) && (self.optional(lhs) || self.optional(rhs)) =>
            {
                let o = comparison(op);
                match (self.optional(lhs), self.optional(rhs)) {
                    (true, false) => format!(
                        "(Option.any (fun v => decide (v {o} {})) {} = true)",
                        go(rhs)?,
                        self.lean_expr(c, lhs, rule)?
                    ),
                    (false, true) => format!(
                        "(Option.any (fun v => decide ({} {o} v)) {} = true)",
                        go(lhs)?,
                        self.lean_expr(c, rhs, rule)?
                    ),
                    // Two optional values compare when both are present.
                    _ => format!(
                        "(Option.any (fun a => Option.any (fun b => decide (a {o} b)) {}) {} = true)",
                        self.lean_expr(c, rhs, rule)?,
                        self.lean_expr(c, lhs, rule)?
                    ),
                }
            }
            Expr::Presence { value, present } => {
                if !self.optional(value) {
                    return Err(unsupported(
                        rule,
                        "presence of a value that is not optional",
                    ));
                }
                format!(
                    "({}.{} = true)",
                    self.lean_expr(c, value, rule)?,
                    if *present { "isSome" } else { "isNone" }
                )
            }
            Expr::Binary { op, lhs, rhs } => {
                let o = match op {
                    B::Add => "+",
                    B::Sub => "-",
                    B::Mul => "*",
                    B::Eq => "=",
                    B::Ne => "≠",
                    B::Lt => "<",
                    B::Le => "≤",
                    B::Gt => ">",
                    B::Ge => "≥",
                    B::And => "∧",
                    B::Or => "∨",
                    // Metamodels hold no times.
                    B::Earlier | B::Later => {
                        return Err(unsupported(rule, "a comparison of times"));
                    }
                    // qed's own rules use no formulas (step 57).
                    B::Div | B::Pow => {
                        return Err(unsupported(rule, "a quotient or a power of a formula"));
                    }
                };
                format!("({} {o} {})", go(lhs)?, go(rhs)?)
            }
            Expr::TextTest { text, shape } => format!(
                "(QedRules.{} {} = true)",
                match shape {
                    qed_model::ir::TextShape::CapitalFirst => "capitalFirst",
                    qed_model::ir::TextShape::LowercaseFirst => "lowercaseFirst",
                    qed_model::ir::TextShape::LettersAndDigits => "lettersAndDigits",
                    qed_model::ir::TextShape::DigitFirst => "digitFirst",
                },
                go(text)?
            ),
            Expr::Reachable {
                value,
                origin,
                edges,
                source,
                target,
            } => {
                let l = self.list_attr(c, edges, rule)?;
                let s = self.member_attr(source, rule)?;
                let t = self.member_attr(target, rule)?;
                let optional = |a: &Attribute| a.multiplicity.lower == 0;
                // An element whose source or target is absent is no edge.
                let edges = match (optional(s), optional(t)) {
                    (false, false) => format!(
                        "{}.toList.map fun qedEdge => (qedEdge.{}, qedEdge.{})",
                        self.ln_own(c, l),
                        lean_ident(&s.name),
                        lean_ident(&t.name)
                    ),
                    (false, true) => format!(
                        "{}.toList.filterMap fun qedEdge => qedEdge.{}.map fun qedEnd => (qedEdge.{}, qedEnd)",
                        self.ln_own(c, l),
                        lean_ident(&t.name),
                        lean_ident(&s.name)
                    ),
                    _ => {
                        return Err(unsupported(
                            rule,
                            "edges from an optional value (only the target may be absent)",
                        ));
                    }
                };
                format!(
                    "(QedRules.Reaches ({edges}) {} {})",
                    go(origin)?,
                    go(value)?
                )
            }
            Expr::ElementsOf {
                all,
                var,
                object,
                list,
                body,
            } => {
                let a = self.any_list(list, rule)?;
                format!(
                    "({} {} ∈ {}.{}.toList, {})",
                    if *all { "∀" } else { "∃" },
                    lean_ident(var),
                    go(object)?,
                    lean_ident(&a.name),
                    go(body)?
                )
            }
            Expr::Distinct {
                var,
                other,
                list,
                filter,
                same,
            } => {
                // Two elements at different places that both meet the
                // filter are not the same: `List.Pairwise`, decided in core.
                let a = self.list_attr(c, list, rule)?;
                let same = go(same)?;
                let pair = if matches!(filter.as_ref(), Expr::BoolLit { value: true }) {
                    format!("¬ {same}")
                } else {
                    format!(
                        "{} → {} → ¬ {same}",
                        go(filter)?,
                        go(&qed_model::expr::rename_param(filter, var, other))?
                    )
                };
                format!(
                    "({}.toList.Pairwise (fun {} {} => {pair}))",
                    self.ln_own(c, a),
                    lean_ident(var),
                    lean_ident(other)
                )
            }
            Expr::Invoke { operation, args } => self.lean_call(c, operation, args, rule)?,
            Expr::Parts {
                all,
                var,
                object,
                body,
            } => self.lean_parts(c, *all, var, object, body, rule)?,
            // Texts (step 35e), with the functions of `QedRules`.
            Expr::Length { text } => format!("({}.length : Int)", go(text)?),
            // A negative exponent reads as 0, as `Int.toNat` does.
            Expr::PowerOfTwo { exponent } => format!("((2 : Int) ^ ({}).toNat)", go(exponent)?),
            Expr::Contains { text, part } => {
                format!("(QedRules.contains {} {} = true)", go(text)?, go(part)?)
            }
            Expr::Concat { first, second } => format!("({} ++ {})", go(first)?, go(second)?),
            Expr::Slice { text, start, end } => {
                format!("(QedRules.slice {} {} {})", go(text)?, go(start)?, go(end)?)
            }
            Expr::Lowercase { text } => format!("(QedRules.lowercase {})", go(text)?),
            // `for each span and the next span of the spans, …` (step
            // 28c): each element with the one after it.
            Expr::Consecutive {
                var,
                next,
                list,
                body,
            } => {
                let a = self.list_attr(c, list, rule)?;
                let bound = |n: &str| {
                    if qed_model::expressions::uses(body, n) {
                        lean_ident(n)
                    } else {
                        "_".to_string()
                    }
                };
                let l = format!("{}.toList", self.ln_own(c, a));
                format!(
                    "(({l}.zip {l}.tail).all (fun ({}, {}) => decide {}) = true)",
                    bound(var),
                    bound(next),
                    go(body)?
                )
            }
            // `for each word w of TEXT, …` (step 28c).
            Expr::EachWord {
                all,
                var,
                text,
                body,
            } => format!(
                "({} {} ∈ QedRules.words {}, {})",
                if *all { "∀" } else { "∃" },
                lean_ident(var),
                go(text)?,
                go(body)?
            ),
            Expr::Spell {
                var,
                index,
                text,
                value,
            } => {
                let bound = |n: &str| {
                    if qed_model::expressions::uses(value, n) {
                        lean_ident(n)
                    } else {
                        "_".to_string()
                    }
                };
                format!(
                    "(QedRules.spell {} (fun {} {} => {}))",
                    go(text)?,
                    bound(var),
                    bound(index),
                    go(value)?
                )
            }
            Expr::Choice { .. } if self.defaulted(e).is_some() => {
                let (value, default) = self.defaulted(e).expect("matched");
                format!(
                    "({}.getD {})",
                    self.lean_expr(c, value, rule)?,
                    go(default)?
                )
            }
            Expr::Choice {
                condition,
                chosen,
                other,
            } => format!(
                "(if {} then {} else {})",
                go(condition)?,
                go(chosen)?,
                go(other)?
            ),
            // `the ids of the literals of the enums followed by … are
            // distinct`: each part a list (walking an attribute collects and
            // flattens), joined, without duplicates.
            Expr::AllDistinct { parts } => {
                let mut terms = Vec::new();
                for (path, key) in self.collected(parts, rule)? {
                    let walk = |obj: &str, a: &Attribute| {
                        let f = if obj == "x" {
                            self.ln_own(c, a)
                        } else {
                            format!("{obj}.{}", lean_ident(&a.name))
                        };
                        match (a.multiplicity.lower, a.multiplicity.upper) {
                            (_, None) | (0, Some(1)) => format!("{f}.toList"),
                            _ => format!("[{f}]"),
                        }
                    };
                    let mut t = walk("x", path[0]);
                    for a in &path[1..] {
                        t = format!("({t}.flatMap fun y => {})", walk("y", a));
                    }
                    if let Some(k) = key {
                        t = format!("({t}.map fun y => y.{})", lean_ident(&k.name));
                    }
                    terms.push(t);
                }
                format!("({}).Nodup", terms.join(" ++ "))
            }
            // `V is one of the ids of the classes of the source followed by
            // …` (step 28c): the values collected from the object.
            Expr::OneOf {
                value,
                object,
                parts,
            } => {
                let o = match &**object {
                    Expr::ParamRef { name } => lean_ident(name),
                    other => go(other)?,
                };
                let mut terms = Vec::new();
                for (path, key) in self.collected(parts, rule)? {
                    let walk = |obj: &str, a: &Attribute| {
                        let f = if obj == "x" {
                            self.ln_own(c, a)
                        } else {
                            format!("{obj}.{}", lean_ident(&a.name))
                        };
                        match (a.multiplicity.lower, a.multiplicity.upper) {
                            (_, None) | (0, Some(1)) => format!("{f}.toList"),
                            _ => format!("[{f}]"),
                        }
                    };
                    let mut t = walk(&o, path[0]);
                    for a in &path[1..] {
                        t = format!("({t}.flatMap fun y => {})", walk("y", a));
                    }
                    if let Some(k) = key {
                        t = format!("({t}.map fun y => y.{})", lean_ident(&k.name));
                    }
                    terms.push(t);
                }
                format!("({} ∈ {})", go(value)?, terms.join(" ++ "))
            }
            Expr::ForAll { var, list, body } | Expr::Exists { var, list, body } => {
                let a = self.list_attr(c, list, rule)?;
                let q = if matches!(e, Expr::ForAll { .. }) {
                    "∀"
                } else {
                    "∃"
                };
                format!(
                    "({q} {} ∈ {}.toList, {})",
                    lean_ident(var),
                    self.ln_own(c, a),
                    go(body)?
                )
            }
            // `(the sum, for each X of the Ys, of VALUE)`: integers added
            // in the order of the list.
            Expr::Accumulate { var, list, value } => {
                let a = self.list_attr(c, list, rule)?;
                format!(
                    "({}.toList.foldl (fun acc {} => acc + {}) (0 : Int))",
                    self.ln_own(c, a),
                    lean_ident(var),
                    go(value)?
                )
            }
            _ => {
                return Err(unsupported(
                    rule,
                    "a value that generated rules do not translate yet (attributes, elements of lists, comparisons, and, or, not, counts)",
                ));
            }
        })
    }
}
