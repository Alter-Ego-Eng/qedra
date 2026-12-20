//! The rules of a metamodel as Rust checks (step 35e): the same rules the
//! Lean propositions of `lean_rules.rs` state, so that qed's Rust code and
//! its Lean gate check one source. A test runs both on every fixture
//! (`crates/model/tests/self_rules.rs`).

use super::*;

impl<'m> Meta<'m> {
    /// Each rule as a method of its class's type returning whether it
    /// holds; leading `for each` quantifiers become arguments, as in Lean, so
    /// that a check reports each failing element. The bodies are laid out on
    /// one line each, outside rustfmt.
    pub(super) fn rust_rules(&self) -> Result<String, CartridgeError> {
        let rust_target = qed_cartridge_api::targets::rust();
        let mut s = String::new();
        // Accessors for the attributes an abstract class gives its kinds.
        for c in &self.model.classes {
            let (fields, kinds) = self.given(c);
            for f in fields {
                let id = rust_ident(&snake(&f.name));
                let arms: Vec<String> = kinds
                    .iter()
                    .map(|k| format!("{}::{k} {{ {id}, .. }}", c.name))
                    .collect();
                s.push_str(&format!(
                    "\n#[rustfmt::skip]\nimpl {} {{\n    /// The {} of every kind.\n    pub fn {id}(&self) -> &{} {{\n        match self {{ {} => {id} }}\n    }}\n}}\n",
                    c.name,
                    qed_model::tuml::names::words(&f.name),
                    qed_cartridge_api::structure::field_type(rust_target, f),
                    arms.join(" | ")
                ));
            }
        }
        for c in &self.model.classes {
            for r in &c.invariants {
                let sentence = qed_model::tuml::condition_text(&r.expr)
                    .map_err(|e| unsupported(&r.id, &e.to_string()))?;
                // The rule's parameters first (`with source (Model)`), as in
                // Lean.
                let mut binders: Vec<(String, String)> = r
                    .params
                    .iter()
                    .map(|p| (rust_ident(&snake(&p.name)), param_type(&p.r#type, true)))
                    .collect();
                let mut e = &r.expr;
                loop {
                    match e {
                        Expr::ForAll { var, list, body } if binders.len() == r.params.len() => {
                            let a = self.list_attr(c, list, &r.id)?;
                            binders.push((rust_ident(&snake(var)), base_type(a, true)));
                            e = body;
                        }
                        Expr::ElementsOf {
                            all: true,
                            var,
                            object,
                            list,
                            body,
                        } if matches!(&**object, Expr::ParamRef { name }
                            if binders.iter().any(|(b, _)| *b == rust_ident(&snake(name)))) =>
                        {
                            let a = self.any_list(list, &r.id)?;
                            binders.push((rust_ident(&snake(var)), base_type(a, true)));
                            e = body;
                        }
                        _ => break,
                    }
                }
                let mut body = reborrow(&contains(&bare(self.rust_term(c, e, &r.id)?)));
                // A rule of a kind is a method of its union, holding for the
                // other kinds; the kind's fields are bound by a `match`.
                let mut owner = c.name.clone();
                if let Some((u, fields, kinds)) = self.variant_of(c) {
                    let bound: Vec<String> = fields
                        .iter()
                        .map(|f| rust_ident(&snake(&f.name)))
                        .filter(|f| {
                            body.match_indices(f.as_str()).any(|(i, _)| {
                                let before = body[..i].chars().next_back();
                                let after = body[i + f.len()..].chars().next();
                                !before.is_some_and(|ch| {
                                    ch.is_alphanumeric() || ch == '_' || ch == '.'
                                }) && !after.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
                            })
                        })
                        .collect();
                    let mut pattern = bound.join(", ");
                    pattern.push_str(if bound.is_empty() { ".." } else { ", .." });
                    let other = if kinds > 1 { ", _ => true" } else { "" };
                    body = format!(
                        "match self {{ {}::{} {{ {pattern} }} => {body}{other} }}",
                        u.name, c.name
                    );
                    owner = u.name.clone();
                }
                let used = |v: &str| {
                    body.match_indices(v).any(|(i, _)| {
                        let before = body[..i].chars().next_back();
                        let after = body[i + v.len()..].chars().next();
                        !before.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
                            && !after.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
                    })
                };
                let mut params = vec!["&self".to_string()];
                for (v, t) in &binders {
                    let v = if used(v) { v.clone() } else { format!("_{v}") };
                    params.push(format!("{v}: &{t}"));
                }
                let name = rust_ident(&snake(&last(&r.id)));
                s.push_str(&format!(
                    "\n#[rustfmt::skip]\nimpl {} {{\n    /// Rule \"{}\": {sentence}.\n    pub fn {name}({}) -> bool {{\n        {body}\n    }}\n}}\n",
                    owner,
                    qed_model::tuml::names::words(&r.name),
                    params.join(", ")
                ));
            }
        }
        Ok(s)
    }

    /// An attribute of the rule's own object, as a place: a field of
    /// `self`; read through its accessor when an abstract class gives it to
    /// its kinds; and, in a rule of a kind, the field the rule's `match`
    /// binds.
    pub(super) fn rs_own(&self, c: &Class, a: &Attribute) -> String {
        if self.is_variant(c) {
            format!("(*{})", rust_ident(&snake(&a.name)))
        } else {
            self.rs_of("self", a)
        }
    }

    /// An attribute of another object, as a place.
    pub(super) fn rs_of(&self, object: &str, a: &Attribute) -> String {
        let f = rust_ident(&snake(&a.name));
        if self.given_to_kinds(a) {
            format!("(*{object}.{f}())")
        } else {
            format!("{object}.{f}")
        }
    }

    /// A value read by a rule, not optional.
    fn rust_plain(&self, c: &'m Class, e: &Expr, rule: &str) -> Result<String, CartridgeError> {
        if self.optional(e) {
            return Err(unsupported(
                rule,
                "an optional value is read only by a comparison or by \"is present\" / \"is absent\"",
            ));
        }
        self.rust_term(c, e, rule)
    }

    /// A condition or value as a Rust expression over `self`; every compound
    /// term is in parentheses. Elements of lists are references.
    pub(super) fn rust_term(
        &self,
        c: &'m Class,
        e: &Expr,
        rule: &str,
    ) -> Result<String, CartridgeError> {
        use qed_model::ir::{BinaryOp as B, UnaryOp as U};
        let go = |e: &Expr| self.rust_plain(c, e, rule);
        // An object whose field is read: an element is a reference already.
        let object = |e: &Expr| match e {
            Expr::ParamRef { name } => Ok(rust_ident(&snake(name))),
            _ => go(e),
        };
        Ok(match e {
            Expr::BoolLit { value } => value.to_string(),
            Expr::IntLit { value } => value.to_string(),
            Expr::StringLit { value } => format!("{value:?}"),
            Expr::EnumLit { literal } => {
                let (e, l) = literal.rsplit_once('.').ok_or_else(|| {
                    unsupported(rule, "an enumeration value without its enumeration")
                })?;
                format!("{}::{l}", last(e))
            }
            Expr::ParamRef { name } => format!("(*{})", rust_ident(&snake(name))),
            Expr::AttrRef { attr } => {
                let a = self.member_attr(attr, rule)?;
                self.rs_own(c, a)
            }
            Expr::Member { object: o, attr } => {
                let a = self.member_attr(attr, rule)?;
                self.rs_of(&object(o)?, a)
            }
            Expr::Count { list } => {
                let a = self.list_attr(c, list, rule)?;
                format!("({}.len() as i64)", self.rs_own(c, a))
            }
            Expr::Unary {
                op: U::Not,
                operand,
            } => format!("(!{})", go(operand)?),
            Expr::Unary {
                op: U::Neg,
                operand,
            } => format!("(-{})", go(operand)?),
            // A comparison with an optional value holds when the value is
            // present and compares so.
            Expr::Binary { op, lhs, rhs }
                if !matches!(op, B::And | B::Or) && (self.optional(lhs) || self.optional(rhs)) =>
            {
                let o = rust_comparison(op);
                match (self.optional(lhs), self.optional(rhs)) {
                    (true, false) => format!(
                        "{}.as_ref().is_some_and(|v| *v {o} {})",
                        self.rust_term(c, lhs, rule)?,
                        go(rhs)?
                    ),
                    (false, true) => format!(
                        "{}.as_ref().is_some_and(|v| {} {o} *v)",
                        self.rust_term(c, rhs, rule)?,
                        go(lhs)?
                    ),
                    // Two optional values compare when both are present.
                    _ => format!(
                        "{}.as_ref().is_some_and(|a| {}.as_ref().is_some_and(|b| *a {o} *b))",
                        self.rust_term(c, lhs, rule)?,
                        self.rust_term(c, rhs, rule)?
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
                    "{}.{}()",
                    self.rust_term(c, value, rule)?,
                    if *present { "is_some" } else { "is_none" }
                )
            }
            // `the final is equal to false`: `!x` (clippy's
            // `bool_comparison`).
            Expr::Binary {
                op: op @ (B::Eq | B::Ne),
                lhs,
                rhs,
            } if matches!(rhs.as_ref(), Expr::BoolLit { .. }) => {
                let Expr::BoolLit { value } = rhs.as_ref() else {
                    unreachable!("matched a literal")
                };
                if *value == matches!(op, B::Eq) {
                    go(lhs)?
                } else {
                    format!("(!{})", go(lhs)?)
                }
            }
            // A text compared with a literal: `c == "_"`, both `&str`.
            Expr::Binary {
                op: op @ (B::Eq | B::Ne),
                lhs,
                rhs,
            } if matches!(rhs.as_ref(), Expr::StringLit { .. })
                || matches!(lhs.as_ref(), Expr::StringLit { .. }) =>
            {
                let side = |e: &Expr| -> Result<String, CartridgeError> {
                    Ok(text_arg(go(e)?).trim_start_matches('&').to_string())
                };
                format!("({} {} {})", side(lhs)?, rust_comparison(op), side(rhs)?)
            }
            Expr::Binary { op, lhs, rhs } => {
                let o = match op {
                    B::Add => "+",
                    B::Sub => "-",
                    B::Mul => "*",
                    B::And => "&&",
                    B::Or => "||",
                    _ => rust_comparison(op),
                };
                format!("({} {o} {})", go(lhs)?, go(rhs)?)
            }
            Expr::TextTest { text, shape } => format!(
                "crate::rule_terms::{}({})",
                match shape {
                    qed_model::ir::TextShape::CapitalFirst => "capital_first",
                    qed_model::ir::TextShape::LowercaseFirst => "lowercase_first",
                    qed_model::ir::TextShape::LettersAndDigits => "letters_and_digits",
                    qed_model::ir::TextShape::DigitFirst => "digit_first",
                },
                text_arg(go(text)?)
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
                // An element whose target is absent is no edge.
                let edges = match (optional(s), optional(t)) {
                    (false, false) => format!(
                        "{}.iter().map(|e| (&{}, &{}))",
                        self.rs_own(c, l),
                        self.rs_of("e", s),
                        self.rs_of("e", t)
                    ),
                    (false, true) => format!(
                        "{}.iter().filter_map(|e| {}.as_ref().map(|t| (&{}, t)))",
                        self.rs_own(c, l),
                        self.rs_of("e", t),
                        self.rs_of("e", s)
                    ),
                    _ => {
                        return Err(unsupported(
                            rule,
                            "edges from an optional value (only the target may be absent)",
                        ));
                    }
                };
                format!(
                    "crate::rule_terms::reaches({edges}, &{}, &{})",
                    go(origin)?,
                    go(value)?
                )
            }
            Expr::ElementsOf {
                all,
                var,
                object: o,
                list,
                body,
            } => {
                let a = self.any_list(list, rule)?;
                format!(
                    "{}.iter().{}(|{}| {})",
                    self.rs_of(&object(o)?, a),
                    if *all { "all" } else { "any" },
                    rust_ident(&snake(var)),
                    bare(go(body)?)
                )
            }
            // `… are distinct`: the parts as one chain of references.
            Expr::AllDistinct { parts } => {
                let mut chains = Vec::new();
                for (path, key) in self.collected(parts, rule)? {
                    let walk = |obj: &str, a: &Attribute| {
                        let f = if obj == "self" {
                            self.rs_own(c, a)
                        } else {
                            self.rs_of(obj, a)
                        };
                        match (a.multiplicity.lower, a.multiplicity.upper) {
                            (_, None) | (0, Some(1)) => format!("{f}.iter()"),
                            _ => format!("std::iter::once(&{f})"),
                        }
                    };
                    let mut t = walk("self", path[0]);
                    for a in &path[1..] {
                        t = format!("{t}.flat_map(|y| {})", walk("y", a));
                    }
                    if let Some(k) = key {
                        t = format!("{t}.map(|y| &{})", self.rs_of("y", k));
                    }
                    chains.push(t);
                }
                let mut joined = chains[0].clone();
                for ch in &chains[1..] {
                    joined = format!("{joined}.chain({ch})");
                }
                format!("crate::rule_terms::distinct({joined})")
            }
            // `V is one of the ids of the classes of the source followed by
            // …` (step 28c): the values collected from the object.
            Expr::OneOf {
                value,
                object: from,
                parts,
            } => {
                let o = object(from)?;
                let mut chains = Vec::new();
                for (path, key) in self.collected(parts, rule)? {
                    let walk = |obj: &str, a: &Attribute| {
                        let f = if obj == "self" {
                            self.rs_own(c, a)
                        } else {
                            self.rs_of(obj, a)
                        };
                        match (a.multiplicity.lower, a.multiplicity.upper) {
                            (_, None) | (0, Some(1)) => format!("{f}.iter()"),
                            _ => format!("std::iter::once(&{f})"),
                        }
                    };
                    let mut t = walk(&o, path[0]);
                    for a in &path[1..] {
                        t = format!("{t}.flat_map(|y| {})", walk("y", a));
                    }
                    if let Some(k) = key {
                        t = format!("{t}.map(|y| &{})", self.rs_of("y", k));
                    }
                    chains.push(t);
                }
                let mut joined = chains[0].clone();
                for ch in &chains[1..] {
                    joined = format!("{joined}.chain({ch})");
                }
                format!("{joined}.any(|y| *y == {})", go(value)?)
            }
            Expr::Distinct {
                var,
                other,
                list,
                filter,
                same,
            } => {
                let a = self.list_attr(c, list, rule)?;
                let same = go(same)?;
                // One key alone is already parenthesised: `!(a == b)`.
                let both = if matches!(filter.as_ref(), Expr::BoolLit { value: true }) {
                    bare(same)
                } else {
                    format!(
                        "{} && {} && {same}",
                        go(filter)?,
                        go(&qed_model::expr::rename_param(filter, var, other))?
                    )
                };
                format!(
                    "crate::rule_terms::pairwise(&{}, |{}, {}| !({both}))",
                    self.rs_own(c, a),
                    rust_ident(&snake(var)),
                    rust_ident(&snake(other))
                )
            }
            Expr::Invoke { operation, args } => self.rust_call(c, operation, args, rule)?,
            // The parts of an object: what the generated walk gives.
            Expr::Parts {
                all,
                var,
                object: o,
                body,
            } => format!(
                "{}.children().into_iter().{}(|{}| {})",
                object(o)?,
                if *all { "all" } else { "any" },
                rust_ident(&snake(var)),
                bare(go(body)?)
            ),
            // Texts (step 35e), through the functions of `rule_terms`, which
            // take any text by reference.
            Expr::Length { text } => {
                format!("crate::rule_terms::length({})", text_arg(go(text)?))
            }
            Expr::PowerOfTwo { exponent } => {
                format!("crate::rule_terms::power_of_two({})", bare(go(exponent)?))
            }
            Expr::Contains { text, part } => format!(
                "crate::rule_terms::contains({}, {})",
                text_arg(go(text)?),
                text_arg(go(part)?)
            ),
            Expr::Concat { first, second } => format!(
                "crate::rule_terms::concat({}, {})",
                text_arg(go(first)?),
                text_arg(go(second)?)
            ),
            Expr::Slice { text, start, end } => format!(
                "crate::rule_terms::slice({}, {}, {})",
                text_arg(go(text)?),
                bare(go(start)?),
                bare(go(end)?)
            ),
            Expr::Lowercase { text } => {
                format!("crate::rule_terms::lowercase({})", text_arg(go(text)?))
            }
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
                    let ident = rust_ident(&snake(n));
                    if qed_model::expressions::uses(body, n) {
                        ident
                    } else {
                        format!("_{ident}")
                    }
                };
                format!(
                    "{}.windows(2).all(|pair| {{ let ({}, {}) = (&pair[0], &pair[1]); {} }})",
                    self.rs_own(c, a),
                    bound(var),
                    bound(next),
                    bare(go(body)?)
                )
            }
            // `for each word w of TEXT, …` (step 28c).
            Expr::EachWord {
                all,
                var,
                text,
                body,
            } => format!(
                "crate::rule_terms::words({}).iter().{}(|{}| {})",
                text_arg(go(text)?),
                if *all { "all" } else { "any" },
                rust_ident(&snake(var)),
                bare(go(body)?)
            ),
            Expr::Spell {
                var,
                index,
                text,
                value,
            } => {
                // A name the value does not read starts with `_`.
                let bound = |n: &str| {
                    let ident = rust_ident(&snake(n));
                    if qed_model::expressions::uses(value, n) {
                        ident
                    } else {
                        format!("_{ident}")
                    }
                };
                format!(
                    "crate::rule_terms::spell({}, |{}, {}| {})",
                    text_arg(go(text)?),
                    bound(var),
                    bound(index),
                    owned_text(value, go(value)?)
                )
            }
            // An optional value with a default: owned for a text, as a
            // choice of texts is.
            Expr::Choice { .. } if self.defaulted(e).is_some() => {
                let (value, default) = self.defaulted(e).expect("matched");
                let v = self.rust_term(c, value, rule)?;
                match default {
                    Expr::StringLit { value } if value.is_empty() => {
                        format!("{v}.clone().unwrap_or_default()")
                    }
                    Expr::StringLit { .. } => {
                        format!(
                            "{v}.clone().unwrap_or_else(|| {}.to_string())",
                            go(default)?
                        )
                    }
                    _ => format!("{v}.unwrap_or({})", go(default)?),
                }
            }
            // A text chosen is owned, whatever each value is.
            Expr::Choice {
                condition,
                chosen,
                other,
            } => {
                let (a, b) = (go(chosen)?, go(other)?);
                if makes_text(e) {
                    format!(
                        "(if {} {{ {} }} else {{ {} }})",
                        bare(go(condition)?),
                        owned_text(chosen, a),
                        owned_text(other, b)
                    )
                } else {
                    format!(
                        "(if {} {{ {} }} else {{ {} }})",
                        bare(go(condition)?),
                        bare(a),
                        bare(b)
                    )
                }
            }
            Expr::ForAll { var, list, body } | Expr::Exists { var, list, body } => {
                let a = self.list_attr(c, list, rule)?;
                format!(
                    "{}.iter().{}(|{}| {})",
                    self.rs_own(c, a),
                    if matches!(e, Expr::ForAll { .. }) {
                        "all"
                    } else {
                        "any"
                    },
                    rust_ident(&snake(var)),
                    bare(go(body)?)
                )
            }
            // `(the sum, for each X of the Ys, of VALUE)`: integers added
            // in the order of the list.
            Expr::Accumulate { var, list, value } => {
                let a = self.list_attr(c, list, rule)?;
                format!(
                    "{}.iter().map(|{}| -> i64 {{ {} }}).sum::<i64>()",
                    self.rs_own(c, a),
                    rust_ident(&snake(var)),
                    bare(go(value)?)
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

/// A text passed to a function of `rule_terms` (which take `&str`): a
/// parameter (`(*name)`, a `&str` already) and a literal as they are, any
/// other text borrowed.
pub(super) fn text_arg(term: String) -> String {
    if let Some(x) = term.strip_prefix("(*").and_then(|t| t.strip_suffix(')'))
        && x.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
    {
        return x.to_string();
    }
    if term.starts_with('"') {
        return term;
    }
    format!("&{term}")
}

/// A text value made owned (`String`), unless its term gives one already.
pub(super) fn owned_text(e: &Expr, term: String) -> String {
    let owned = matches!(
        e,
        Expr::Concat { .. } | Expr::Slice { .. } | Expr::Lowercase { .. } | Expr::Spell { .. }
    ) || (matches!(e, Expr::Choice { .. }) && makes_text(e));
    if owned {
        bare(term)
    } else {
        format!("{}.to_string()", text_arg(term).trim_start_matches('&'))
    }
}

/// Whether a value is a text by its form: a literal, a text made from
/// texts, or a choice between such values (step 35e). Generated Rust owns
/// such values when the branches of a choice could differ in type.
pub(super) fn makes_text(e: &Expr) -> bool {
    match e {
        Expr::StringLit { .. }
        | Expr::Concat { .. }
        | Expr::Slice { .. }
        | Expr::Lowercase { .. }
        | Expr::Spell { .. } => true,
        Expr::Choice { chosen, other, .. } => makes_text(chosen) || makes_text(other),
        _ => false,
    }
}

/// A term without its outer parentheses, when they enclose all of it.
pub(super) fn bare(t: String) -> String {
    if !(t.starts_with('(') && t.ends_with(')')) {
        return t;
    }
    let mut depth = 0i32;
    for (i, ch) in t.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && i + 1 < t.len() {
                    return t;
                }
            }
            _ => {}
        }
    }
    t[1..t.len() - 1].to_string()
}

fn rust_comparison(op: &qed_model::ir::BinaryOp) -> &'static str {
    use qed_model::ir::BinaryOp as B;
    match op {
        B::Eq => "==",
        B::Ne => "!=",
        B::Lt => "<",
        B::Le => "<=",
        B::Gt => ">",
        B::Ge => ">=",
        _ => "==",
    }
}

/// `xs.iter().any(|x| (*x) == v)`, a membership test as quantifiers print
/// it, written `xs.contains(&v)` (clippy's `manual_contains`).
fn contains(body: &str) -> String {
    const ANY: &str = ".iter().any(|";
    let mut out = String::new();
    let mut rest = body;
    while let Some(i) = rest.find(ANY) {
        out.push_str(&rest[..i]);
        let after = &rest[i + ANY.len()..];
        let rewritten = after.split_once("| ").and_then(|(var, tail)| {
            let tail = tail.strip_prefix(&format!("(*{var}) == "))?;
            // The compared value runs to the parenthesis closing `any(`.
            let mut depth = 1;
            let end = tail.char_indices().find_map(|(j, ch)| {
                match ch {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                (depth == 0).then_some(j)
            })?;
            let value = &tail[..end];
            let mentions = value.match_indices(var).any(|(k, _)| {
                let before = value[..k].chars().next_back();
                let next = value[k + var.len()..].chars().next();
                !before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '#')
                    && !next.is_some_and(|c| c.is_alphanumeric() || c == '_')
            });
            (!mentions).then(|| (format!(".contains(&{value})"), &tail[end + 1..]))
        });
        match rewritten {
            Some((text, tail)) => {
                out.push_str(&text);
                rest = tail;
            }
            None => {
                out.push_str(ANY);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `&(*x)` written as `x`: a place read through an accessor or bound by a
/// `match` is a reference already (clippy's `borrow_deref_ref`).
fn reborrow(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some(i) = rest.find("&(*") {
        out.push_str(&rest[..i]);
        let inner = &rest[i + 3..];
        let mut depth = 1;
        let mut end = None;
        for (j, ch) in inner.char_indices() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(j) = end else {
            out.push_str(&rest[i..]);
            return out;
        };
        out.push_str(&inner[..j]);
        rest = &inner[j + 1..];
    }
    out.push_str(rest);
    out
}
