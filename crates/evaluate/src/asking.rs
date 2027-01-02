//! Questions put to a person (step 55): what the rules of a model still wait
//! for on some facts, each value as a question in the words of the model.

use std::collections::HashMap;

use qed_model::ir::{AttrKind, Attribute, PrimType, Sensitivity, TypeRef};
use qed_model::library::{Awaiting, Cause, Inquiry, Judgement, Outcome, Reason as Told};
use qed_model::tuml::names::words;

use crate::program::{Feature, Program};
use crate::value::CauseKey;
use crate::{Options, World};

/// What is waited for: questions, and what no question can settle.
#[derive(Debug, Clone, Default)]
pub struct Waited {
    /// Those that the most rules wait for first.
    pub inquiries: Vec<Inquiry>,
    pub others: Vec<Told>,
}

impl<'p> World<'p> {
    /// The values that undecided rules and preferences depend on, each as a
    /// question, once. On a thread with a large stack, as [`World::judge`].
    pub fn inquire(&self, options: Options) -> Waited {
        let mut places: HashMap<(usize, &'p str), usize> = HashMap::new();
        let mut out = Waited::default();
        for (judgement, why) in self.judge_why(options) {
            if judgement.outcome != Outcome::Undecided {
                continue;
            }
            for r in why.list().into_iter().filter_map(|r| self.told(r)) {
                let asked = (r.object.zip(r.feature)).and_then(|(at, feature)| {
                    let class = self.objects[at].class;
                    let Some(Feature::Attribute(a)) = self.program.feature(class, feature) else {
                        return None;
                    };
                    let kind = kind(self.program, a)?;
                    Some((at, feature, a, kind))
                });
                let Some((at, feature, a, kind)) = asked else {
                    let told = Told {
                        cause: r.cause.cause(),
                        object: r.object.map(|o| self.objects[o].name.to_string()),
                        feature: r.feature.map(words),
                        text: r.text.to_string(),
                    };
                    if !out.others.contains(&told) {
                        out.others.push(told);
                    }
                    continue;
                };
                let waits = awaiting(&judgement);
                if let Some(place) = places.get(&(at, feature)) {
                    out.inquiries[*place].decides.push(waits);
                    continue;
                }
                places.insert((at, feature), out.inquiries.len());
                let object = &self.objects[at];
                let class = self.program.class(object.class).name.clone();
                let closer = if r.cause == CauseKey::Uncertain {
                    format!(", closer than {}", r.text)
                } else {
                    String::new()
                };
                out.inquiries.push(Inquiry {
                    question: format!(
                        "What is the {} of {class} {}{kind}{closer}?",
                        words(&a.name),
                        object.name
                    ),
                    object: object.name.to_string(),
                    class_name: class,
                    feature: words(&a.name),
                    description: a.description.clone(),
                    unit: a.unit.as_ref().map(|u| u.name.clone()),
                    choices: choices(self.program, a),
                    cause: r.cause.cause(),
                    reason: r.text.to_string(),
                    decides: vec![waits],
                });
            }
        }
        // A preference never comes before a rule.
        out.inquiries.sort_by_key(|i| {
            let rules = i.decides.iter().filter(|d| d.weight.is_none()).count();
            let weight: i64 = i.decides.iter().filter_map(|d| d.weight).sum();
            // What somebody already said they do not know comes last.
            (
                i.cause == Cause::Unknown,
                std::cmp::Reverse(rules),
                std::cmp::Reverse(weight),
            )
        });
        out
    }
}

fn awaiting(j: &Judgement) -> Awaiting {
    Awaiting {
        object: j.object.clone(),
        class_name: j.class_name.clone(),
        element: j.element.clone(),
        name: j.name.clone(),
        weight: j.weight,
    }
}

/// The values of an enumeration, as the model names them; `yes` and `no`.
fn choices(program: &Program, a: &Attribute) -> Vec<String> {
    match &a.r#type {
        TypeRef::EnumTypeRef { target } => {
            let all = program.model().enums.iter().find(|e| e.id == *target);
            all.map_or_else(Vec::new, |e| {
                e.literals.iter().map(|l| l.name.clone()).collect()
            })
        }
        TypeRef::PrimTypeRef {
            prim: PrimType::Bool,
        } => vec!["yes".into(), "no".into()],
        _ => Vec::new(),
    }
}

/// What a question says of the values an attribute may have; none of what one
/// answer cannot give: a list, an object, a secret.
pub(crate) fn kind(program: &Program, a: &Attribute) -> Option<String> {
    let secret = matches!(a.sensitivity, Some(Sensitivity::Secret));
    if a.multiplicity.upper != Some(1) || a.kind == AttrKind::Ref || secret {
        return None;
    }
    let mut said = match &a.r#type {
        TypeRef::ClassTypeRef { .. } => return None,
        TypeRef::EnumTypeRef { .. } => format!(": {}", either(&choices(program, a))),
        TypeRef::PrimTypeRef { prim } => match prim {
            PrimType::Bool => ": yes or no".to_string(),
            PrimType::Int | PrimType::Decimal => {
                let range = a.range.as_ref().map(|r| r.text(a.decimals));
                let whole = *prim == PrimType::Int && a.unit.is_none();
                let of = match &a.unit {
                    Some(u) => format!(", in {}", u.name),
                    None if whole => ", a whole number".to_string(),
                    None => ", a number".to_string(),
                };
                match range {
                    Some(r) if a.unit.is_some() => format!("{of}, {r}"),
                    Some(r) => format!("{of} {r}"),
                    None => of,
                }
            }
            PrimType::String | PrimType::Id => match (a.minimum_length, a.length) {
                (Some(least), Some(most)) if least == most => {
                    format!(", a text of {most} characters")
                }
                (_, Some(most)) if !a.default_length => {
                    format!(", a text of at most {most} characters")
                }
                _ => ", a text".to_string(),
            },
            PrimType::Moment => ", a moment such as 2026-12-24T09:30:00Z".to_string(),
            PrimType::Date => ", a date such as 2026-12-24".to_string(),
        },
    };
    if a.multiplicity.lower == 0 {
        said += ", or none";
    }
    Some(said)
}

/// `Wood, Steel or Cardboard`.
pub(crate) fn either(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} or {last}", most.join(", ")),
    }
}
