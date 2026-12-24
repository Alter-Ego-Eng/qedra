//! Associations read as verbs (step 37d, asked for by step 49): a reading
//! declared with an association (`- the house stands on the parcel`), and
//! the relative clauses that use it (`the parcel that the house stands on`,
//! `the house that stands on the parcel`, `for each space that the house
//! contains, …`). They resolve to the navigation and the quantifiers over
//! association ends the gate already reads (`Linked`, `LinkedEach`), so a
//! reading adds words, never a meaning.

use super::*;
use crate::ir::{AssociationEnd, Reading};
use crate::tuml::syntax::{AFTER_VALUE, ReadingDecl, Rel};

/// Whether `words` name the end, as it is named or in the singular
/// (`space` for the end `spaces`).
fn names(words: &[String], end: &AssociationEnd) -> bool {
    if words.is_empty() {
        return false;
    }
    let written = camel(words);
    // The end's name or another name of it (step 37a), as written or in
    // the singular.
    std::iter::once(&end.name).chain(&end.synonyms).any(|name| {
        written == *name
            || crate::naming::plural(&crate::naming::snake(&written)) == crate::naming::snake(name)
    })
}

/// Whether two forms of a verb's word differ at most by number, by
/// spelling (`contains` and `contain`, `carries` and `carry`; step 37h).
fn agree(a: &str, b: &str) -> bool {
    a == b || crate::naming::plural(a) == b || crate::naming::plural(b) == a
}

/// The verb as a singular subject takes it. A reading whose subject is
/// written as the plural of its class (`the spaces lie in the house`) is
/// kept as `lies in`, so it prints with its subject in the singular, as
/// every reading does (`the space lies in the house`; asked by ink).
fn singular_verb(subject_words: &[String], end: &AssociationEnd, verb: &[String]) -> String {
    let written = crate::naming::snake(&camel(subject_words));
    let class = crate::naming::snake(&end.participant);
    let first = &verb[0];
    let plural_subject = written == end.name && crate::naming::plural(&class) == end.name;
    if plural_subject && (!first.ends_with('s') || first.ends_with("ss")) {
        std::iter::once(crate::naming::plural(first))
            .chain(verb[1..].iter().cloned())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        verb.join(" ")
    }
}

/// Whether a verb as written is the declared verb, its first word in
/// either number (`the spaces that the houses contain`, `the house that
/// contains the space` for `the house contains the spaces`).
fn same_verb(written: &[String], declared: &[String]) -> bool {
    written.len() == declared.len()
        && !written.is_empty()
        && agree(&written[0], &declared[0])
        && written[1..] == declared[1..]
}

/// Whether `written` is a past participle of the verb's word
/// (`contained`, `placed`, `carried`, `stopped`, `held`).
fn participle(written: &str, word: &str) -> bool {
    super::participles::bases(word).iter().any(|b| {
        super::participles::participles(b)
            .iter()
            .any(|f| f == written)
    })
}

/// Whether a passive as written is the declared verb's
/// (`contained` for `contains`, `placed in` for `places in`).
fn same_passive(written: &[String], declared: &[String]) -> bool {
    written.len() == declared.len()
        && !written.is_empty()
        && participle(&written[0], &declared[0])
        && written[1..] == declared[1..]
}

/// The readings declared with an association whose ends are `ends`.
pub(super) fn declared(
    ends: &[AssociationEnd],
    decls: &[ReadingDecl],
) -> Result<Vec<Reading>, Error> {
    let mut out: Vec<Reading> = Vec::new();
    for d in decls {
        let w = &d.words;
        let split = ends.iter().find_map(|s| {
            (1..w.len()).find_map(|k| {
                if !names(&w[..k], s) {
                    return None;
                }
                ends.iter().filter(|o| o.id != s.id).find_map(|o| {
                    (k + 1..w.len()).rev().find_map(|t| {
                        (w[t] == "the" && names(&w[t + 1..], o)).then(|| (s, k, &w[k..t], o))
                    })
                })
            })
        });
        let Some((subject, k, verb, object)) = split else {
            let names: Vec<String> = ends.iter().map(|e| words(&e.name)).collect();
            return Err(Error::at(
                d.pos,
                format!(
                    "a reading is \"the END VERB the END\" with two ends of the association ({})",
                    names.join(", ")
                ),
            ));
        };
        if verb.is_empty() {
            return Err(Error::at(
                d.pos,
                "a reading needs a verb between its two ends",
            ));
        }
        if let Some(bad) = verb
            .iter()
            .find(|v| AFTER_VALUE.contains(&v.as_str()) || !is_valid_word(v))
        {
            return Err(Error::at(
                d.pos,
                format!(
                    "\"{bad}\" cannot be part of a verb: a verb uses lowercase words other than {}",
                    AFTER_VALUE.join(", ")
                ),
            ));
        }
        let reading = Reading {
            subject: subject.id.clone(),
            verb: singular_verb(&w[..k], subject, verb),
            object: object.id.clone(),
        };
        if out
            .iter()
            .any(|r| r.subject == reading.subject && r.verb == reading.verb)
        {
            return Err(Error::at(d.pos, "this reading is declared twice"));
        }
        out.push(reading);
    }
    Ok(out)
}

impl Resolver {
    /// The far end a relative clause names, from the object of the scope:
    /// `head` is the object named (`parcel`), `rel` the clause.
    pub(super) fn relative_end<'m>(
        &self,
        scope: &Scope<'m>,
        head: &Name,
        rel: &Rel,
    ) -> Result<&'m AssociationEnd, Error> {
        let model = scope.model;
        let pos = match rel {
            Rel::Object(_, pos) => *pos,
            Rel::Subject(_, object) | Rel::Passive(_, object) => object.pos,
        };
        let Some(class) = scope.class else {
            return Err(Error::at(
                pos,
                "a relative clause reads an association from an object: only in rules, conditions and preferences of a class",
            ));
        };
        let kinds = kinds(model, &model.classes[class].id);
        let end = |id: &str| {
            model
                .associations
                .iter()
                .flat_map(|a| &a.ends)
                .find(|e| e.id == id)
        };
        let mut found: Vec<&'m AssociationEnd> = Vec::new();
        let mut known = Vec::new();
        let mut pairs = Vec::new();
        for a in &model.associations {
            for r in &a.readings {
                let (Some(s), Some(o)) = (end(&r.subject), end(&r.object)) else {
                    continue;
                };
                known.push(format!(
                    "the {} {} the {}",
                    words(&s.name),
                    r.verb,
                    words(&o.name)
                ));
                let verb: Vec<String> = r.verb.split(' ').map(str::to_string).collect();
                // The verb as written where the clause names this reading's
                // ends, for hints (step 37f).
                let written: Option<&[String]> = match rel {
                    Rel::Object(w, _) => (1..w.len()).find_map(|k| {
                        (names(&w[..k], s)
                            && kinds.contains(&s.participant)
                            && names(&head.words, o))
                        .then(|| &w[k..])
                    }),
                    Rel::Subject(v, object) => (names(&object.words, o)
                        && kinds.contains(&o.participant)
                        && names(&head.words, s))
                    .then_some(v.as_slice()),
                    Rel::Passive(v, subject) => (names(&subject.words, s)
                        && kinds.contains(&s.participant)
                        && names(&head.words, o))
                    .then_some(v.as_slice()),
                };
                if let Some(w) = written
                    && w.len() == verb.len()
                    && w[1..] == verb[1..]
                    && w[0] != verb[0]
                {
                    pairs.push((w[0].clone(), verb[0].clone()));
                }
                let far = match rel {
                    // `the parcel that the house stands on`, from the house.
                    Rel::Object(w, _) => (w.len() > verb.len()
                        && same_verb(&w[w.len() - verb.len()..], &verb)
                        && names(&w[..w.len() - verb.len()], s)
                        && kinds.contains(&s.participant)
                        && names(&head.words, o))
                    .then_some(o),
                    // `the house that stands on the parcel`, from the parcel.
                    Rel::Subject(v, object) => (same_verb(v, &verb)
                        && names(&object.words, o)
                        && kinds.contains(&o.participant)
                        && names(&head.words, s))
                    .then_some(s),
                    // `the space that is contained by the house`, from the
                    // house.
                    Rel::Passive(v, subject) => (same_passive(v, &verb)
                        && names(&subject.words, s)
                        && kinds.contains(&s.participant)
                        && names(&head.words, o))
                    .then_some(o),
                };
                if let Some(f) = far
                    && !found.iter().any(|x| x.id == f.id)
                {
                    found.push(f);
                }
            }
        }
        let clause = match rel {
            Rel::Object(w, _) => format!("the {} that the {}", head.words.join(" "), w.join(" ")),
            Rel::Subject(v, o) => format!(
                "the {} that {} the {}",
                head.words.join(" "),
                v.join(" "),
                o.words.join(" ")
            ),
            Rel::Passive(v, o) => format!(
                "the {} that is {} by the {}",
                head.words.join(" "),
                v.join(" "),
                o.words.join(" ")
            ),
        };
        match found.as_slice() {
            [one] => Ok(one),
            [] => Err(Error {
                more: (!pairs.is_empty()).then(|| {
                    Box::new(crate::tuml::More {
                        verbs: pairs,
                        ..Default::default()
                    })
                }),
                ..Error::at(
                    head.pos,
                    if known.is_empty() {
                        format!(
                            "\"{clause}\": no association declares a reading (\"- the house contains the spaces\", after its ends)"
                        )
                    } else {
                        format!(
                            "\"{clause}\" matches no reading of an association for a {}; declared: {}{}",
                            model.classes[class].name,
                            known.join("; "),
                            if let Rel::Passive(v, _) = rel
                                && !super::participles::known(&v[0])
                            {
                                " (a passive is read from the verb's past participle, such as \"contained\" or \"held\"; for a verb whose participle qed does not know, write the clause in the active: \"the space that the house holds\")"
                            } else {
                                ""
                            }
                        )
                    },
                )
            }),
            _ => Err(Error::at(
                head.pos,
                format!(
                    "\"{clause}\" matches several readings ({}): name the end instead",
                    found
                        .iter()
                        .map(|e| e.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )),
        }
    }

    /// `the parcel that the house stands on`: the object at that end.
    pub(super) fn relative(
        &self,
        scope: &Scope<'_>,
        head: &Name,
        rel: &Rel,
    ) -> Result<Expr, Error> {
        let far = self.relative_end(scope, head, rel)?;
        if far.multiplicity.upper != Some(1) {
            return Err(Error::at(
                head.pos,
                format!(
                    "the {0} are a list: read them with \"for each {1} that …, …\" or \"there is a {1} that … such that …\"",
                    words(&far.name),
                    head.words.join(" ")
                ),
            ));
        }
        Ok(Expr::Linked {
            end: far.id.clone(),
        })
    }

    /// `for each space that the house contains, …`, `there is a space that
    /// the house contains such that …`.
    pub(super) fn each(
        &self,
        scope: &Scope<'_>,
        all: bool,
        var: &Name,
        rel: &Rel,
        body: &syntax::Expr,
    ) -> Result<Expr, Error> {
        let far = self.relative_end(scope, var, rel)?;
        if far.multiplicity.upper == Some(1) {
            return Err(Error::at(
                var.pos,
                format!(
                    "the {} is one object: read it as \"the {} that …\"",
                    words(&far.name),
                    var.words.join(" ")
                ),
            ));
        }
        let (var, body) = self.linked_each(scope, var, &far.id, body)?;
        Ok(Expr::LinkedEach {
            all,
            var,
            end: far.id.clone(),
            body: Box::new(body),
        })
    }
}

/// The class and its superclasses.
fn kinds(model: &crate::ir::Model, class: &str) -> Vec<String> {
    let mut kinds = vec![class.to_string()];
    while let Some(sup) = model
        .classes
        .iter()
        .find(|c| Some(&c.id) == kinds.last())
        .and_then(|c| c.superclass.clone())
    {
        if kinds.contains(&sup) {
            break;
        }
        kinds.push(sup);
    }
    kinds
}
