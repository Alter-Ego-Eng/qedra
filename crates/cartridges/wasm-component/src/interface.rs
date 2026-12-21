//! The WIT interface of the component (step 54d): the decisions of the
//! bounded view (types, names, refusals, documentation) as an instance of
//! WIT's metamodel (`model/self/wit.tuml`), printed by the printing grammar
//! `model/grammar/wit.print.ebnf`.

use std::sync::LazyLock;

use qed_cartridge_api::bounded::{BoundedClass, BoundedQuery, Kind, words, words_num};
use qed_cartridge_api::targets::{self, ValueKind};
use qed_cartridge_api::{CartridgeError, doc};
use qed_cartridge_rust_no_std::state_type;
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammar::unparse::print;
use qed_model::grammars::PrintingGrammar;
use qed_model::wit::{Document, EnumCase, Function, Interface, Item, Param, World};

use crate::{Gen, kebab, refusals, wit_ident};

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "wit.print",
        include_str!("../../../../model/grammar/wit.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/wit.print.ebnf: {e}"))
});

/// Documentation as the comment writes it: its lines without trailing
/// spaces; none when it has no line.
fn documentation(text: &str) -> Option<String> {
    let lines: Vec<&str> = doc::lines(text).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

fn function(
    text: &str,
    name: String,
    params: Vec<Param>,
    result: String,
    r#static: bool,
) -> Function {
    Function {
        documentation: documentation(text),
        name,
        r#static,
        params,
        result: Some(result),
    }
}

fn failed(e: String) -> CartridgeError {
    CartridgeError::Transformation(format!("wasm-component: {e}"))
}

impl Gen<'_> {
    /// The `.wit` file, printed by the grammar.
    pub(crate) fn wit(&self) -> Result<String, CartridgeError> {
        let value = serde_json::to_value(self.document()?).map_err(|e| failed(e.to_string()))?;
        print(&GRAMMAR, "document", &value).map_err(failed)
    }

    fn document(&self) -> Result<Document, CartridgeError> {
        let mut text = self
            .model
            .description
            .clone()
            .unwrap_or_else(|| format!("The model {}.", self.model.name));
        text.push_str(
            "\n\nEvery event returns `result<_, refusal>`; when refused, nothing changes.\n\
             The ranges and rules of the model always hold.",
        );
        let mut items = vec![Item::EnumItem {
            documentation: Some(
                "Why an event did not happen. The object is then unchanged.".into(),
            ),
            name: "refusal".into(),
            cases: refusals()
                .into_iter()
                .map(|st| EnumCase {
                    documentation: documentation(&st.description),
                    name: st.name.clone(),
                })
                .collect(),
        }];
        for e in &self.model.enums {
            items.push(Item::EnumItem {
                documentation: documentation(&format!(
                    "{}\n\nModel element `{}`.",
                    e.description.as_deref().unwrap_or(&e.name),
                    e.id
                )),
                name: wit_ident(&e.name),
                cases: e
                    .literals
                    .iter()
                    .map(|l| EnumCase {
                        documentation: l.description.as_deref().and_then(documentation),
                        name: wit_ident(&l.name),
                    })
                    .collect(),
            });
        }
        for c in self.core.classes() {
            items.extend(self.class_items(c)?);
        }
        Ok(Document {
            model: self.model.name.clone(),
            version: self.model.version,
            package: self.package(),
            interface: Interface {
                documentation: text,
                name: "model".into(),
                items,
            },
            world: World {
                documentation: Some(
                    "A sandboxed component: it exports the model and imports nothing.".into(),
                ),
                name: format!("{}-component", kebab(&self.model.name)),
                exports: vec!["model".into()],
            },
        })
    }

    /// The states of a class's machine, then the class as a resource.
    fn class_items(&self, c: &BoundedClass<'_>) -> Result<Vec<Item>, CartridgeError> {
        let mut items = Vec::new();
        if let (Some(m), Some(t)) = (c.machine, state_type(c)) {
            items.push(Item::EnumItem {
                documentation: documentation(&format!(
                    "{}\n\nModel element `{}`.",
                    m.description
                        .clone()
                        .unwrap_or_else(|| format!("The states of {} {}.", m.name, c.class.name)),
                    m.id
                )),
                name: wit_ident(&t),
                cases: m
                    .states
                    .iter()
                    .map(|st| EnumCase {
                        documentation: st.description.as_deref().and_then(documentation),
                        name: wit_ident(&st.name),
                    })
                    .collect(),
            });
        }
        let res = wit_ident(&c.class.name);
        let mut functions = vec![function(
            &format!(
                "A new {} with its initial values; `rule-broken` if they break a rule.",
                c.class.name
            ),
            "create".into(),
            Vec::new(),
            format!("result<{res}, refusal>"),
            true,
        )];
        for v in &c.values {
            let mut text =
                v.attr.description.clone().unwrap_or_else(|| {
                    format!("The {} of the {}.", words(&v.attr.name), c.class.name)
                });
            match (&v.kind, v.capacity) {
                (Kind::IntKind { range: r }, None) => text.push_str(&format!(
                    " From {} to {}.",
                    words_num(r.min),
                    words_num(r.max)
                )),
                (Kind::IntKind { range: r }, Some(n)) => text.push_str(&format!(
                    " At most {n} values, each from {} to {}.",
                    words_num(r.min),
                    words_num(r.max)
                )),
                (_, Some(n)) => text.push_str(&format!(" At most {n} values.")),
                _ => {}
            }
            let ty = self.wit_type(&v.kind)?;
            let ty = if v.capacity.is_some() {
                targets::spell(targets::wit(), ValueKind::Lists, &ty)
            } else {
                ty
            };
            functions.push(function(
                &text,
                wit_ident(&v.attr.name),
                Vec::new(),
                ty,
                false,
            ));
        }
        if let (Some(m), Some(t)) = (c.machine, state_type(c)) {
            functions.push(function(
                &format!("The current state of `{}`.", m.name),
                wit_ident(&m.name),
                Vec::new(),
                wit_ident(&t),
                false,
            ));
        }
        for e in &c.events {
            let mut text = format!("The event `{}`.", words(&e.name));
            for t in &e.transitions {
                text.push_str(&format!("\n- `{}`", t.id));
                if let Some(d) = &t.description {
                    text.push_str(&format!(": {}", doc::summary(d)));
                }
            }
            for p in e.params {
                if let Some(r) = &p.range {
                    text.push_str(&format!(
                        "\n`out-of-range` unless the {} is from {} to {}.",
                        words(&p.name),
                        words_num(r.min),
                        words_num(r.max)
                    ));
                }
            }
            let params = e
                .params
                .iter()
                .zip(&e.kinds)
                .map(|(p, k)| {
                    Ok(Param {
                        name: wit_ident(&p.name),
                        r#type: self.param_wit_type(k)?,
                    })
                })
                .collect::<Result<_, CartridgeError>>()?;
            functions.push(function(
                &text,
                wit_ident(&e.name),
                params,
                "result<_, refusal>".into(),
                false,
            ));
        }
        for bq in self.queries.iter().filter(|q| q.class == c.class.id) {
            functions.push(self.query_function(c, bq)?);
        }
        items.push(Item::ResourceItem {
            documentation: documentation(&format!(
                "{}\n\nModel element `{}`. Its values change only through its events.",
                c.class
                    .description
                    .clone()
                    .unwrap_or_else(|| format!("A {}.", c.class.name)),
                c.class.id
            )),
            name: res,
            functions,
        });
        Ok(items)
    }

    /// A query: a method giving the matching values of the list.
    fn query_function(
        &self,
        c: &BoundedClass<'_>,
        bq: &BoundedQuery<'_>,
    ) -> Result<Function, CartridgeError> {
        let q = bq.query;
        let (list, ranged) = self.query_list(c, bq)?;
        let mut text = q
            .description
            .clone()
            .unwrap_or_else(|| format!("The query `{}`.", words(&q.name)));
        text.push_str(&format!("\n\nModel element `{}`.", q.id));
        for (p, k) in q.params.iter().zip(&bq.kinds) {
            if let Kind::IntKind { range: r } = k {
                text.push_str(&format!(
                    "\n`out-of-range` unless the {} is from {} to {}.",
                    words(&p.name),
                    words_num(r.min),
                    words_num(r.max)
                ));
            }
        }
        let params = q
            .params
            .iter()
            .zip(&bq.kinds)
            .map(|(p, k)| {
                Ok(Param {
                    name: wit_ident(&p.name),
                    r#type: self.param_wit_type(k)?,
                })
            })
            .collect::<Result<_, CartridgeError>>()?;
        let items = targets::spell(
            targets::wit(),
            ValueKind::Lists,
            &self.wit_type(&list.kind)?,
        );
        let result = if ranged {
            format!("result<{items}, refusal>")
        } else {
            items
        };
        Ok(function(&text, wit_ident(&q.name), params, result, false))
    }
}
