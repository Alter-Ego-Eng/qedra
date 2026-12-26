//! What each question gives, on the objects of the model and on its
//! elements.

use std::collections::{BTreeMap, BTreeSet};

use qed_model::answers::{Answer, Finding, Quote};
use qed_model::ir::{Invariant, Preference, Sensitivity};
use qed_model::metamodels;
use qed_model::questions::Question;
use qed_model::tuml::question::{self, Read};
use qed_model::tuml::{Pos, fix, names};

use crate::objects::{Evaluation, asked, evaluate, mirror};
use crate::references::read_by;
use crate::subject::{Hidden, Subject, class_in, error, listed, name_words, unknown};
use crate::{Evaluate, Stop, about, happening};

/// An answer with nothing found yet.
pub(crate) fn nothing() -> Answer {
    Answer {
        question: None,
        verdict: None,
        found: None,
        total: None,
        findings: Vec::new(),
        left_out: None,
        unevaluated: None,
        hidden: Vec::new(),
    }
}

/// An answer that lists what was found, as many findings as `limit`.
pub(crate) fn found(findings: Vec<Finding>, limit: usize) -> Answer {
    let n = findings.len();
    counted(findings, n, limit)
}

fn counted(mut findings: Vec<Finding>, found: usize, limit: usize) -> Answer {
    let mut left = findings.len().saturating_sub(limit);
    findings.truncate(limit);
    for f in &mut findings {
        // One finding may quote many sentences: an actor's rights.
        let quotes = match f {
            Finding::Object { quotes, .. }
            | Finding::RuleBroken { quotes, .. }
            | Finding::Sentence { quotes }
            | Finding::Indirect { quotes, .. }
            | Finding::Conditional { quotes, .. }
            | Finding::OutOfRange { quotes, .. }
            | Finding::Permission { quotes, .. }
            | Finding::Outcome { quotes, .. }
            | Finding::Refused { quotes, .. } => quotes,
            Finding::Forbidden { .. } | Finding::Change { .. } | Finding::Silence { .. } => {
                continue;
            }
        };
        left += quotes.len().saturating_sub(limit.max(1));
        quotes.truncate(limit.max(1));
    }
    Answer {
        found: Some(found as i64),
        left_out: (left > 0).then_some(left as i64),
        findings,
        ..nothing()
    }
}

/// Where the question names a part, by the class of words it is read as.
pub(crate) fn position(read: &Read, text: &str) -> Pos {
    read.spans.iter().find(|s| s.text == text).map_or(
        Pos {
            line: 1,
            column: 1,
            patch: true,
        },
        |s| s.pos,
    )
}

/// The canonical form of the question, and its answer.
pub(crate) fn answer(
    subject: &Subject,
    read: Read,
    limit: usize,
    run: &Evaluate,
) -> Result<(String, Answer), Stop> {
    let mut question = read.question.clone();
    let made = match &mut question {
        Question::Selection { class_name, .. } => select(subject, &read, class_name, limit, run)?,
        Question::Counting { class_name, .. } => Answer {
            findings: Vec::new(),
            left_out: None,
            hidden: Vec::new(),
            ..select(subject, &read, class_name, 0, run)?
        },
        Question::Statement {
            quantity,
            class_name,
            ..
        } => statement(subject, &read, quantity == "every", class_name, limit, run)?,
        Question::StatementOf { instance, .. } => statement_of(subject, &read, instance, run)?,
        Question::Breakers {
            subject: class,
            rule,
        } => breakers(subject, &read, class.as_mut(), rule.as_deref(), limit, run)?,
        Question::RulesBroken { instance } => rules_broken(subject, &read, instance, limit, run)?,
        Question::Happening { .. } => happening::happens(subject, &read)?,
        q => about::about(subject, &read, q, limit)?,
    };
    let form = question::print(&question)
        .ok_or_else(|| Stop::Failed("the question cannot be written by its grammar".into()))?;
    Ok((form, made))
}

/// What a condition gives on every object of a class.
struct Tried {
    /// The objects, in the order written, with what the condition gives:
    /// nothing when it has no value.
    objects: Vec<(String, Option<bool>)>,
    /// The attributes the condition reads.
    reads: Vec<String>,
    /// For elements of the model: the one each object is in.
    elements: Option<BTreeMap<String, Option<String>>>,
}

impl Tried {
    fn holding(&self) -> usize {
        self.objects.iter().filter(|o| o.1 == Some(true)).count()
    }
    fn unevaluated(&self) -> Option<i64> {
        let n = self.objects.iter().filter(|o| o.1.is_none()).count();
        (n > 0).then_some(n as i64)
    }

    /// The objects that give `wanted`, as findings, each with the values
    /// its condition reads, and how many there are.
    fn findings(&self, subject: &Subject, wanted: bool, hidden: &mut Hidden) -> Vec<Finding> {
        let mut out = Vec::new();
        let mut seen = BTreeSet::new();
        for (name, _) in self.objects.iter().filter(|o| o.1 == Some(wanted)) {
            match &self.elements {
                None => out.push(object(subject, name, &self.reads, hidden)),
                Some(elements) => {
                    let element = elements.get(name).cloned().flatten();
                    let Some(id) = element.filter(|id| seen.insert(id.clone())) else {
                        continue;
                    };
                    out.extend(sentence(subject, &id, hidden));
                }
            }
        }
        out
    }
}

/// An element by its own sentence; one that holds a value never shown only
/// by its name.
pub(crate) fn sentence(subject: &Subject, id: &str, hidden: &mut Hidden) -> Option<Finding> {
    match quote(subject, id, hidden) {
        Some(q) => Some(Finding::Sentence { quotes: vec![q] }),
        None => {
            let name = id.split('.').next()?.to_string();
            Some(Finding::Object {
                name,
                quotes: Vec::new(),
            })
        }
    }
}

/// The sentence of an element, noting an attribute whose value is not
/// shown.
pub(crate) fn quote(subject: &Subject, id: &str, hidden: &mut Hidden) -> Option<Quote> {
    let q = subject.quote(id);
    if q.is_none()
        && let Some(f) = subject
            .slot_feature(id)
            .filter(|f| subject.sensitive(f).is_some())
    {
        hidden.add(f);
    }
    q
}

/// The values an object has for the attributes read, as it writes them.
fn values(subject: &Subject, name: &str, reads: &[String], hidden: &mut Hidden) -> Vec<Quote> {
    let Some(i) = subject.all.instances.iter().find(|i| i.name == name) else {
        return Vec::new();
    };
    i.slots
        .iter()
        .filter(|s| reads.contains(&s.feature))
        .filter_map(|s| {
            let id = format!("{name}.{}", names::last_segment(&s.feature));
            quote(subject, &id, hidden)
        })
        .collect()
}

fn object(subject: &Subject, name: &str, reads: &[String], hidden: &mut Hidden) -> Finding {
    Finding::Object {
        name: name.to_string(),
        quotes: values(subject, name, reads, hidden),
    }
}

/// Refuses a condition that reads a secret: a yes or a no about it would
/// tell it, one guess at a time.
fn no_secret(subject: &Subject, reads: &[String], at: Pos) -> Result<(), Stop> {
    match reads
        .iter()
        .find(|r| subject.sensitive(r) == Some(&Sensitivity::Secret))
    {
        Some(r) => Err(error(
            at,
            format!("the {} is a secret: no question reads it", name_words(r)),
        )
        .into()),
        None => Ok(()),
    }
}

/// The condition of a question tried on every object of `class_name`: a
/// class of the model, or of the metamodel, whose objects are the model's
/// elements. The class is given back as it is declared.
fn tried(
    subject: &Subject,
    read: &Read,
    class_name: &mut String,
    run: &Evaluate,
) -> Result<Tried, Stop> {
    let at = position(read, class_name);
    let text = &subject.sources[0].text;
    if let Some(c) = subject.class(class_name) {
        let class = c.id.clone();
        *class_name = c.name.clone();
        let condition = question::condition(text, &subject.used, &class, at, read)?;
        let reads = condition
            .as_ref()
            .map_or_else(Vec::new, |p| read_by(subject, &p.condition));
        no_secret(subject, &reads, at)?;
        let of = |id: &str| subject.lineage(id).iter().any(|c| c.id == class);
        let all: Vec<String> = subject
            .all
            .instances
            .iter()
            .filter(|i| of(&i.class))
            .map(|i| i.name.clone())
            .collect();
        let given = match condition {
            Some(p) => Some(evaluate(
                &subject.all,
                vec![asked(&p.id, &class, p.condition)],
                run,
            )?),
            None => None,
        };
        return Ok(Tried {
            objects: outcomes(all, given.as_deref()),
            reads,
            elements: None,
        });
    }
    let meta = metamodels::qed();
    let Some(c) = class_in(meta, class_name) else {
        let mut names: Vec<String> = subject.all.classes.iter().map(|c| c.name.clone()).collect();
        let message = format!(
            "the model has no class {class_name}; it has {}",
            listed(&names)
        );
        // The model's own names first: the metamodel's only when none of
        // them is near.
        if fix::nearest(class_name, &names).is_empty() {
            names.extend(meta.classes.iter().map(|c| c.name.clone()));
        }
        return Err(unknown(at, class_name, message, names).into());
    };
    let class = c.id.clone();
    let used = std::slice::from_ref(meta);
    let condition = question::condition(
        "Model Asked, version 1, uses Qed.\n",
        used,
        &class,
        at,
        read,
    )?;
    let mirror = mirror(subject);
    let of = |id: &str| {
        crate::subject::lineage(meta, id)
            .iter()
            .any(|c| c.id == class)
    };
    let all = mirror
        .model
        .instances
        .iter()
        .filter(|i| of(&i.class))
        .map(|i| i.name.clone())
        .collect();
    let given = match condition {
        Some(p) => Some(evaluate(
            &mirror.model,
            vec![asked(&p.id, &class, p.condition)],
            run,
        )?),
        None => None,
    };
    Ok(Tried {
        objects: outcomes(all, given.as_deref()),
        reads: Vec::new(),
        elements: Some(mirror.elements.into_iter().collect()),
    })
}

/// What was evaluated for each object; every object, when nothing is asked
/// of them.
fn outcomes(all: Vec<String>, given: Option<&[Evaluation]>) -> Vec<(String, Option<bool>)> {
    let Some(given) = given else {
        return all.into_iter().map(|n| (n, Some(true))).collect();
    };
    let by: BTreeMap<&str, &str> = given
        .iter()
        .map(|e| (e.instance.as_str(), e.result.as_str()))
        .collect();
    all.into_iter()
        .map(|n| {
            let r = by.get(n.as_str()).and_then(|r| truth(r));
            (n, r)
        })
        .collect()
}

fn truth(result: &str) -> Option<bool> {
    match result {
        "holds" => Some(true),
        "fails" => Some(false),
        _ => None,
    }
}

fn select(
    subject: &Subject,
    read: &Read,
    class_name: &mut String,
    limit: usize,
    run: &Evaluate,
) -> Result<Answer, Stop> {
    let t = tried(subject, read, class_name, run)?;
    let mut hidden = Hidden::default();
    let findings = t.findings(subject, true, &mut hidden);
    Ok(Answer {
        total: read.condition().then_some(t.objects.len() as i64),
        unevaluated: t.unevaluated(),
        hidden: hidden.names(),
        ..counted(findings, t.holding(), limit)
    })
}

/// `Is it true that every …`: yes, or no with the objects for which it is
/// not; `some`: no, or yes with those for which it is. What cannot be
/// evaluated leaves it unknown, unless the others decide.
fn statement(
    subject: &Subject,
    read: &Read,
    every: bool,
    class_name: &mut String,
    limit: usize,
    run: &Evaluate,
) -> Result<Answer, Stop> {
    let t = tried(subject, read, class_name, run)?;
    let decides = !every;
    let decided = t.objects.iter().any(|o| o.1 == Some(decides));
    let verdict = match (decided, t.unevaluated()) {
        (true, _) => {
            if every {
                "No"
            } else {
                "Yes"
            }
        }
        (false, Some(_)) => "Unknown",
        (false, None) => {
            if every {
                "Yes"
            } else {
                "No"
            }
        }
    };
    let mut hidden = Hidden::default();
    let findings = t.findings(subject, decides, &mut hidden);
    Ok(Answer {
        verdict: Some(verdict.into()),
        total: Some(t.objects.len() as i64),
        unevaluated: t.unevaluated(),
        hidden: hidden.names(),
        ..counted(findings, t.holding(), limit)
    })
}

/// The class of an object of the model named in a question.
fn class_of(subject: &Subject, read: &Read, instance: &str) -> Result<String, Stop> {
    match subject.all.instances.iter().find(|i| i.name == instance) {
        Some(i) => Ok(i.class.clone()),
        None => {
            let names: Vec<String> = subject
                .all
                .instances
                .iter()
                .map(|i| i.name.clone())
                .collect();
            let message = if names.is_empty() {
                format!("the model writes no objects, so {instance} is none")
            } else {
                format!(
                    "the model writes no object {instance}; it writes {}",
                    listed(&names)
                )
            };
            Err(unknown(position(read, instance), instance, message, names).into())
        }
    }
}

fn statement_of(
    subject: &Subject,
    read: &Read,
    instance: &str,
    run: &Evaluate,
) -> Result<Answer, Stop> {
    let class = class_of(subject, read, instance)?;
    let at = position(read, instance);
    let text = &subject.sources[0].text;
    let Some(p) = question::condition(text, &subject.used, &class, at, read)? else {
        return Err(error(at, "a question of truth has a condition").into());
    };
    let reads = read_by(subject, &p.condition);
    no_secret(subject, &reads, at)?;
    let given = evaluate(&subject.all, vec![asked(&p.id, &class, p.condition)], run)?;
    let result = given
        .iter()
        .find(|e| e.instance == instance)
        .and_then(|e| truth(&e.result));
    let mut hidden = Hidden::default();
    let findings = vec![object(subject, instance, &reads, &mut hidden)];
    Ok(Answer {
        verdict: Some(
            match result {
                Some(true) => "Yes",
                Some(false) => "No",
                None => "Unknown",
            }
            .into(),
        ),
        unevaluated: result.is_none().then_some(1),
        findings,
        hidden: hidden.names(),
        ..nothing()
    })
}

/// The rules of the model, each as the condition that asks it, of the
/// objects of its class.
fn rules<'m>(subject: &'m Subject, class: Option<&str>) -> Vec<(&'m Invariant, Preference)> {
    let line: Option<Vec<&str>> =
        class.map(|c| subject.lineage(c).iter().map(|c| c.id.as_str()).collect());
    let kind_of = |id: &str| class.is_some_and(|c| subject.lineage(id).iter().any(|k| k.id == c));
    subject
        .all
        .classes
        .iter()
        .filter(|c| line.as_ref().is_none_or(|l| l.contains(&c.id.as_str())) || kind_of(&c.id))
        .flat_map(|c| c.invariants.iter().map(move |i| (c, i)))
        .filter(|(_, i)| i.params.is_empty())
        .map(|(c, i)| (i, asked(&i.id, &c.id, i.expr.clone())))
        .collect()
}

/// `Which CLASS breaks a rule?`: every object with every rule it breaks.
fn breakers(
    subject: &Subject,
    read: &Read,
    class: Option<&mut String>,
    rule: Option<&str>,
    limit: usize,
    run: &Evaluate,
) -> Result<Answer, Stop> {
    let class_id = match class {
        Some(name) => {
            let Some(c) = subject.class(name) else {
                let names: Vec<String> =
                    subject.all.classes.iter().map(|c| c.name.clone()).collect();
                let message = format!("the model has no class {name}; it has {}", listed(&names));
                return Err(unknown(position(read, name), name, message, names).into());
            };
            *name = c.name.clone();
            Some(c.id.clone())
        }
        None => None,
    };
    let mut all = rules(subject, class_id.as_deref());
    if let Some(r) = rule {
        let names: Vec<String> = all.iter().map(|(i, _)| names::words(&i.name)).collect();
        all.retain(|(i, _)| names::words(&i.name) == r);
        if all.is_empty() {
            let message = format!(
                "there is no rule \"{r}\" here; there are {}",
                listed(&names)
            );
            return Err(unknown(position(read, r), r, message, names).into());
        }
    }
    let of = |id: &str| {
        class_id
            .as_ref()
            .is_none_or(|c| subject.lineage(id).iter().any(|k| &k.id == c))
    };
    broken(subject, all, &|i| of(&i.class), limit, run)
}

fn rules_broken(
    subject: &Subject,
    read: &Read,
    instance: &str,
    limit: usize,
    run: &Evaluate,
) -> Result<Answer, Stop> {
    let class = class_of(subject, read, instance)?;
    let all = rules(subject, Some(&class));
    broken(subject, all, &|i| i.name == instance, limit, run).map(|a| Answer {
        // The rules of one object are counted, not objects.
        found: Some(a.findings.len() as i64 + a.left_out.unwrap_or(0)),
        total: None,
        ..a
    })
}

fn broken(
    subject: &Subject,
    rules: Vec<(&Invariant, Preference)>,
    of: &dyn Fn(&qed_model::ir::Instance) -> bool,
    limit: usize,
    run: &Evaluate,
) -> Result<Answer, Stop> {
    let by: BTreeMap<String, &Invariant> = rules.iter().map(|(i, p)| (p.id.clone(), *i)).collect();
    let given = evaluate(
        &subject.all,
        rules.into_iter().map(|(_, p)| p).collect(),
        run,
    )?;
    let objects: Vec<&str> = subject
        .all
        .instances
        .iter()
        .filter(|i| of(i))
        .map(|i| i.name.as_str())
        .collect();
    let mut hidden = Hidden::default();
    let mut findings = Vec::new();
    let (mut breaking, mut unevaluated) = (BTreeSet::new(), BTreeSet::new());
    for e in given
        .iter()
        .filter(|e| objects.contains(&e.instance.as_str()))
    {
        let Some(rule) = by.get(&e.element) else {
            continue;
        };
        match truth(&e.result) {
            Some(true) => {}
            None => {
                unevaluated.insert(e.instance.as_str());
            }
            Some(false) => {
                breaking.insert(e.instance.as_str());
                let mut quotes: Vec<Quote> =
                    quote(subject, &rule.id, &mut hidden).into_iter().collect();
                let reads = read_by(subject, &rule.expr);
                quotes.extend(values(subject, &e.instance, &reads, &mut hidden));
                findings.push(Finding::RuleBroken {
                    name: e.instance.clone(),
                    rule: names::words(&rule.name),
                    quotes,
                });
            }
        }
    }
    let n = breaking.len();
    Ok(Answer {
        total: Some(objects.len() as i64),
        unevaluated: (!unevaluated.is_empty()).then_some(unevaluated.len() as i64),
        hidden: hidden.names(),
        ..counted(findings, n, limit)
    })
}
