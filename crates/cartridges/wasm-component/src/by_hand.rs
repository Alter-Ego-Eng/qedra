//! Back to back (step 54d): the interface the grammar prints is, byte for
//! byte, the one the hand-written printer it replaced wrote, on every
//! domain model and fixture the component accepts. That printer is kept
//! here, unchanged, as the oracle.

use qed_cartridge_api::bounded::{BoundedClass, BoundedQuery, Kind, words, words_num};
use qed_cartridge_api::targets::{self, ValueKind};
use qed_cartridge_api::{CartridgeError, doc};
use qed_cartridge_rust_no_std::{Core, state_type};

use crate::{Gen, kebab, refusals, wit_ident};

impl Gen<'_> {
    pub(crate) fn wit_by_hand(&self) -> Result<String, CartridgeError> {
        let mut s = self.header("//");
        s.push_str(&format!("package {};\n\n", self.package()));
        let mut text = self
            .model
            .description
            .clone()
            .unwrap_or_else(|| format!("The model {}.", self.model.name));
        text.push_str(
            "\n\nEvery event returns `result<_, refusal>`; when refused, nothing changes.\n\
             The ranges and rules of the model always hold.",
        );
        s.push_str(&doc::rust(&text, ""));
        s.push_str("interface model {\n");
        s.push_str(
            "    /// Why an event did not happen. The object is then unchanged.\n    enum refusal {\n",
        );
        for st in refusals() {
            s.push_str(&doc::rust(&st.description, "        "));
            s.push_str(&format!("        {},\n", st.name));
        }
        s.push_str("    }\n");
        for e in &self.model.enums {
            s.push('\n');
            s.push_str(&doc::rust(
                &format!(
                    "{}\n\nModel element `{}`.",
                    e.description.as_deref().unwrap_or(&e.name),
                    e.id
                ),
                "    ",
            ));
            s.push_str(&format!("    enum {} {{\n", wit_ident(&e.name)));
            for l in &e.literals {
                if let Some(d) = &l.description {
                    s.push_str(&doc::rust(d, "        "));
                }
                s.push_str(&format!("        {},\n", wit_ident(&l.name)));
            }
            s.push_str("    }\n");
        }
        for c in self.core.classes() {
            s.push_str(&self.resource_by_hand(c)?);
        }
        s.push_str("}\n\n");
        s.push_str(&format!(
            "/// A sandboxed component: it exports the model and imports nothing.\nworld {}-component {{\n    export model;\n}}\n",
            kebab(&self.model.name)
        ));
        Ok(s)
    }
    fn resource_by_hand(&self, c: &BoundedClass<'_>) -> Result<String, CartridgeError> {
        let mut s = String::from("\n");
        if let (Some(m), Some(t)) = (c.machine, state_type(c)) {
            s.push_str(&doc::rust(
                &format!(
                    "{}\n\nModel element `{}`.",
                    m.description
                        .clone()
                        .unwrap_or_else(|| format!("The states of {} {}.", m.name, c.class.name)),
                    m.id
                ),
                "    ",
            ));
            s.push_str(&format!("    enum {} {{\n", wit_ident(&t)));
            for st in &m.states {
                if let Some(d) = &st.description {
                    s.push_str(&doc::rust(d, "        "));
                }
                s.push_str(&format!("        {},\n", wit_ident(&st.name)));
            }
            s.push_str("    }\n\n");
        }
        s.push_str(&doc::rust(
            &format!(
                "{}\n\nModel element `{}`. Its values change only through its events.",
                c.class
                    .description
                    .clone()
                    .unwrap_or_else(|| format!("A {}.", c.class.name)),
                c.class.id
            ),
            "    ",
        ));
        let res = wit_ident(&c.class.name);
        s.push_str(&format!("    resource {res} {{\n"));
        s.push_str(&format!(
            "        /// A new {} with its initial values; `rule-broken` if they break a rule.\n        create: static func() -> result<{res}, refusal>;\n",
            c.class.name
        ));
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
            s.push_str(&doc::rust(&text, "        "));
            let ty = self.wit_type(&v.kind)?;
            s.push_str(&format!(
                "        {}: func() -> {};\n",
                wit_ident(&v.attr.name),
                if v.capacity.is_some() {
                    targets::spell(targets::wit(), ValueKind::Lists, &ty)
                } else {
                    ty
                }
            ));
        }
        if let (Some(m), Some(t)) = (c.machine, state_type(c)) {
            s.push_str(&format!(
                "        /// The current state of `{}`.\n        {}: func() -> {};\n",
                m.name,
                wit_ident(&m.name),
                wit_ident(&t)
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
            s.push_str(&doc::rust(&text, "        "));
            let params: Vec<String> = e
                .params
                .iter()
                .zip(&e.kinds)
                .map(|(p, k)| {
                    Ok(format!(
                        "{}: {}",
                        wit_ident(&p.name),
                        self.param_wit_type(k)?
                    ))
                })
                .collect::<Result<_, CartridgeError>>()?;
            s.push_str(&format!(
                "        {}: func({}) -> result<_, refusal>;\n",
                wit_ident(&e.name),
                params.join(", ")
            ));
        }
        for bq in self.queries.iter().filter(|q| q.class == c.class.id) {
            s.push_str(&self.query_wit_by_hand(c, bq)?);
        }
        s.push_str("    }\n");
        Ok(s)
    }
    /// A query in WIT: a method giving the matching values of the list.
    fn query_wit_by_hand(
        &self,
        c: &BoundedClass<'_>,
        bq: &BoundedQuery<'_>,
    ) -> Result<String, CartridgeError> {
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
        let params: Vec<String> = q
            .params
            .iter()
            .zip(&bq.kinds)
            .map(|(p, k)| {
                Ok(format!(
                    "{}: {}",
                    wit_ident(&p.name),
                    self.param_wit_type(k)?
                ))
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
        let mut s = doc::rust(&text, "        ");
        s.push_str(&format!(
            "        {}: func({}) -> {result};\n",
            wit_ident(&q.name),
            params.join(", ")
        ));
        Ok(s)
    }
}

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");

#[test]
fn the_grammar_prints_what_the_hand_written_printer_printed() {
    let mut compared = Vec::new();
    for dir in ["model/domain", "model/fixtures"] {
        let mut files: Vec<_> = std::fs::read_dir(format!("{ROOT}/{dir}"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
            .collect();
        files.sort();
        for f in files {
            let Ok(model) = qed_model::tuml::parse(&std::fs::read_to_string(&f).unwrap()) else {
                continue;
            };
            let Ok(core) = Core::new(&model) else {
                continue;
            };
            if qed_cartridge_api::bounded::view(&model, targets::wit()).is_err() {
                continue;
            }
            let Ok(queries) = qed_cartridge_api::bounded::queries(&model, targets::wit()) else {
                continue;
            };
            let g = Gen {
                model: &model,
                core: &core,
                queries,
            };
            if g.check_names().is_err() {
                continue;
            }
            let (Ok(hand), grammar) = (g.wit_by_hand(), g.wit()) else {
                continue;
            };
            let grammar = grammar.unwrap_or_else(|e| panic!("{}: {e}", f.display()));
            assert!(
                grammar == hand,
                "{}:\n--- by hand\n{hand}\n--- by the grammar\n{grammar}",
                f.display()
            );
            compared.push(hand);
        }
    }
    // A ratchet: the models the component accepts.
    assert!(
        compared.len() >= 5,
        "only {} interfaces compared",
        compared.len()
    );
    // Every construct of the grammar was compared at least once.
    let seen = compared.concat();
    let missing: Vec<&str> = [
        "    resource ",
        "    enum ",
        ": static func() -> ",
        "func(value: ",
        ", ",
        "    ///\n",
        "        /// - `",
        "-> list<",
        "-> result<list<",
    ]
    .into_iter()
    .filter(|c| !seen.contains(c))
    .collect();
    assert!(missing.is_empty(), "never compared: {missing:?}");
}
