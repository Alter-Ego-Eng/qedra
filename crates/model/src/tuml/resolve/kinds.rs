//! Kinds of objects (step 58): `the elevation is a ListedElevation`, a test
//! of the kind of object a value holds, and the attributes of that kind read
//! where the test holds (`the heights of the elevation`). A union of kinds
//! is an abstract class with its kinds, contained as one object.
//!
//! The resolver keeps what kind tests show while it reads a condition, as
//! the Lean gate does (`Ctx.learn`): the right side of `and` sees the tests
//! on its left, that of `or` the tests under `not` on its left, and a
//! conditional value's chosen value the tests of its condition. It picks the
//! attribute of the kind a test shows; the gate checks that every attribute
//! of a kind is read where a test shows it (rule E.KindRead).

use super::*;

/// What holds where the condition holds: its kind tests, alone or joined by
/// `and`.
pub(super) fn shown(e: &Expr) -> Vec<(Expr, String)> {
    match e {
        Expr::KindTest { value, kind } => vec![((**value).clone(), kind.clone())],
        Expr::Binary {
            op: crate::ir::BinaryOp::And,
            lhs,
            rhs,
        } => [shown(lhs), shown(rhs)].concat(),
        _ => Vec::new(),
    }
}

/// What holds where the condition fails: its kind tests under `not`, alone
/// or joined by `or`.
pub(super) fn shown_false(e: &Expr) -> Vec<(Expr, String)> {
    match e {
        Expr::Unary {
            op: crate::ir::UnaryOp::Not,
            operand,
        } => shown(operand),
        Expr::Binary {
            op: crate::ir::BinaryOp::Or,
            lhs,
            rhs,
        } => [shown_false(lhs), shown_false(rhs)].concat(),
        _ => Vec::new(),
    }
}

/// Whether a condition as written tests a kind, so that its parts are read
/// in the order that lets the tests show kinds.
pub(super) fn tests_kind(e: &syntax::Expr) -> bool {
    use syntax::Expr as S;
    match e {
        S::KindTest(..) => true,
        S::Not(x) => tests_kind(x),
        S::Binary(_, l, r) => tests_kind(l) || tests_kind(r),
        _ => false,
    }
}

impl Resolver {
    /// `f`, where the kind tests `facts` hold.
    pub(super) fn knowing<T>(&self, facts: Vec<(Expr, String)>, f: impl FnOnce() -> T) -> T {
        let n = facts.len();
        self.known.borrow_mut().extend(facts);
        let out = f();
        let mut known = self.known.borrow_mut();
        let len = known.len();
        known.truncate(len - n);
        out
    }

    /// The classes that are kinds of the class `target`, directly or
    /// through others, in the model's order.
    pub(super) fn kinds_of<'m>(&self, model: &'m Model, target: &str) -> Vec<&'m crate::ir::Class> {
        model
            .classes
            .iter()
            .filter(|c| {
                let mut seen = Vec::new();
                let mut up = c.superclass.clone();
                while let Some(s) = up {
                    if s == target {
                        return true;
                    }
                    if seen.contains(&s) {
                        break;
                    }
                    up = model
                        .classes
                        .iter()
                        .find(|k| k.id == s)
                        .and_then(|k| k.superclass.clone());
                    seen.push(s);
                }
                false
            })
            .collect()
    }

    /// `the NAME of OBJECT` where the object's class `target` has no such
    /// attribute: the attribute of a kind of it, that a kind test shows the
    /// object to be of, else the one kind that has it.
    pub(super) fn kind_attr<'m>(
        &self,
        model: &'m Model,
        target: &str,
        object: &Expr,
        name: &syntax::Name,
    ) -> Result<Option<&'m Attribute>, Error> {
        let n = self.name(name)?;
        let shown: Vec<String> = self
            .known
            .borrow()
            .iter()
            .filter(|(o, _)| o == object)
            .map(|(_, k)| k.clone())
            .collect();
        let kinds = self.kinds_of(model, target);
        let found =
            |c: &crate::ir::Class| self.find_attr(model, self.classes.get(&c.name).copied(), &n);
        if let Some(a) = kinds
            .iter()
            .filter(|c| shown.contains(&c.id))
            .find_map(|c| found(c))
        {
            return Ok(Some(a));
        }
        let mut having: Vec<(&str, &Attribute)> = kinds
            .iter()
            .filter_map(|c| found(c).map(|a| (c.name.as_str(), a)))
            .collect();
        having.dedup_by(|a, b| a.1.id == b.1.id);
        match having.as_slice() {
            [] => Ok(None),
            [(_, a)] => Ok(Some(a)),
            several => Err(Error::at(
                name.pos,
                format!(
                    "the {} is an attribute of several kinds of {target} ({}): test the kind first (\"… is a {} and …\")",
                    name.words.join(" "),
                    several
                        .iter()
                        .map(|(k, _)| *k)
                        .collect::<Vec<_>>()
                        .join(", "),
                    several[0].0
                ),
            )),
        }
    }

    /// `VALUE is a KIND`: the value holds an object, and the kind is a kind
    /// of its class.
    pub(super) fn kind_test(
        &self,
        scope: &Scope<'_>,
        value: &syntax::Expr,
        kind: &Ident,
    ) -> Result<Expr, Error> {
        let object = self.expr(scope, value)?;
        let class = match &object {
            Expr::ParamRef { name } => scope
                .params
                .iter()
                .find(|p| &p.name == name)
                .map(|p| p.r#type.clone()),
            Expr::AttrRef { attr } | Expr::Member { attr, .. } => scope
                .model
                .classes
                .iter()
                .flat_map(|c| &c.attrs)
                .find(|a| &a.id == attr)
                .map(crate::expr::read_type),
            other => crate::expr::type_of(scope.model, other),
        };
        let Some(TypeRef::ClassTypeRef { target }) = class else {
            return Err(Error::at(
                kind.pos,
                format!(
                    "\"is a {}\" tests the kind of an object, and what comes before \"is\" is not one (an attribute holding an object, an element of a list of objects, or an attribute of one)",
                    kind.text
                ),
            ));
        };
        let k = scope
            .model
            .classes
            .iter()
            .find(|c| c.name == kind.text || c.synonyms.iter().any(|s| s == &kind.text))
            .ok_or_else(|| {
                Error::at(kind.pos, format!("unknown class {}", kind.text))
                    .about(&kind.text, self.class_names())
            })?;
        let kinds = self.kinds_of(scope.model, &target);
        if !kinds.iter().any(|c| c.id == k.id) {
            let names: Vec<&str> = kinds.iter().map(|c| c.name.as_str()).collect();
            return Err(Error::at(
                kind.pos,
                if names.is_empty() {
                    format!(
                        "{} is not a kind of {target}, which has no kinds: only an object of a class with kinds (\"A {} is a kind of {target}\") can be tested for one",
                        k.name, k.name
                    )
                } else {
                    format!(
                        "{} is not a kind of {target}: test for one of its kinds ({})",
                        k.name,
                        names.join(", ")
                    )
                },
            ));
        }
        Ok(Expr::KindTest {
            value: Box::new(object),
            kind: k.id.clone(),
        })
    }
}
