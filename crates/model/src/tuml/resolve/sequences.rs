//! Quantifiers over the order of a list and over the words of a text (step
//! 28c): `for each span and the next span of the spans, …` and `for each
//! word w of the canonical, …`.

use super::*;

impl Resolver {
    /// A name a quantifier gives, which may not hide an attribute or a
    /// parameter.
    fn fresh(&self, scope: &Scope<'_>, n: &Name, what: &str) -> Result<String, Error> {
        let v = self.name(n)?;
        if scope.params.iter().any(|p| p.name == v)
            || self.find_attr(scope.model, scope.class, &v).is_some()
        {
            return Err(Error::at(
                n.pos,
                format!(
                    "\"{}\" already names an attribute or parameter: give {what} another name",
                    n.words.join(" ")
                ),
            ));
        }
        Ok(v)
    }

    /// `for each VAR and the next VAR of the LIST, BODY`: both elements are
    /// named in the body like parameters, with the list's type.
    pub(super) fn consecutive(
        &self,
        scope: &Scope<'_>,
        var: &Name,
        next: &Name,
        list: &Name,
        body: &syntax::Expr,
    ) -> Result<Expr, Error> {
        let attr = self.list_attr(scope, list)?;
        if attr.multiplicity.upper == Some(1) {
            return Err(Error::at(
                list.pos,
                "the next element is the next of a list: name a list after \"of the\"",
            ));
        }
        let v = self.fresh(scope, var, "the element")?;
        let n = self.fresh(scope, next, "the next element")?;
        let mut params = scope.params.to_vec();
        for name in [&v, &n] {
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
                r#type: crate::expr::read_type(attr),
                range: attr.range.clone(),
                length: attr.length,
                capacity: None,
            });
        }
        let inner = Scope {
            model: scope.model,
            class: scope.class,
            params: &params,
            post: scope.post,
            bound: Some(var.clone()),
        };
        Ok(Expr::Consecutive {
            var: v,
            next: n,
            list: attr.id.clone(),
            body: Box::new(self.expr(&inner, body)?),
        })
    }

    /// `for each word VAR of TEXT, BODY` (all) or `there is a word VAR of
    /// TEXT such that BODY`: the word is named in the body, a text.
    pub(super) fn each_word(
        &self,
        scope: &Scope<'_>,
        all: bool,
        var: &Name,
        text: &syntax::Expr,
        body: &syntax::Expr,
    ) -> Result<Expr, Error> {
        let text = self.expr(scope, text)?;
        let v = self.fresh(scope, var, "the word")?;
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
                prim: crate::ir::PrimType::String,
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
        Ok(Expr::EachWord {
            all,
            var: v,
            text: Box::new(text),
            body: Box::new(self.expr(&inner, body)?),
        })
    }
}
