//! The record of a change: who proposed it, who approved it and why, as a
//! model in the repository beside the change (`Proposal` and `Approval` of
//! `model/self/ownership.tuml`); and the approvals GitHub knows of. A record
//! is a text: whoever can write it can write any name in it.

use qed_model::instances::Datum;
use qed_model::ir::{Instance, Model, Slot};
use qed_model::objects;
use qed_model::ownership::{Approval, Proposal};
use qed_model::tuml::{self, workspace};
use serde_json::Value;

use super::policy::{Policy, account};
use crate::{Error, Result};

/// An approval as it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
    pub account: String,
    /// The change it is of; none: whoever gave the approvals says that it is
    /// of this one.
    pub change: Option<String>,
    /// Whether the account is known to be a program.
    pub program: bool,
}

/// Who proposed a change, and what was approved.
#[derive(Debug, Clone, Default)]
pub struct Asked {
    pub proposers: Vec<String>,
    pub approvals: Vec<Given>,
    /// Approvals that are not of this change, each with the reason.
    pub ignored: Vec<(String, String)>,
}

impl Asked {
    #[must_use]
    pub fn and(mut self, other: Asked) -> Asked {
        self.proposers.extend(other.proposers);
        self.approvals.extend(other.approvals);
        self.ignored.extend(other.ignored);
        self
    }
}

/// A record, read.
#[derive(Debug, Clone)]
struct Record {
    model: Model,
    proposal: Option<Proposal>,
    approvals: Vec<Approval>,
}

fn read(file: &str, text: &str) -> Result<Record> {
    let own = workspace::shipped("Ownership").unwrap_or_default();
    let own = tuml::parse(own).map_err(Error::unread)?;
    let used = [own];
    let model = tuml::parse_all_with(text, &used)
        .map_err(|e| Error::unread_all(file, &e))?
        .0;
    let whole = workspace::compose(&model, &used);
    let wrong = |e: String| Error::unread(format!("{file}: {e}"));
    let (mut proposal, mut approvals) = (None, Vec::new());
    for i in &model.instances {
        match i.class.as_str() {
            "Proposal" if proposal.is_some() => {
                return Err(wrong(
                    "it has two Proposals: write one record for each change".into(),
                ));
            }
            "Proposal" => proposal = Some(objects::read(&whole, &i.name).map_err(wrong)?),
            "Approval" => approvals.push(objects::read(&whole, &i.name).map_err(wrong)?),
            other => {
                return Err(wrong(format!(
                    "a record holds a Proposal and its Approvals, not the {other} {}",
                    i.name
                )));
            }
        }
    }
    Ok(Record {
        model,
        proposal,
        approvals,
    })
}

/// Whether a text is a record and nothing else, so that it is no part of
/// what is approved: a model with anything besides is a model like another.
pub(super) fn is_record(text: &str) -> bool {
    if !super::policy::is_policy(text) {
        return false;
    }
    let Ok(r) = read("", text) else { return false };
    let bare = Model {
        instances: Vec::new(),
        description: None,
        ..r.model.clone()
    };
    let head = format!(
        "Model {}, version {}, uses Ownership.\n",
        bare.name, bare.version
    );
    !r.model.instances.is_empty() && tuml::parse(&head).is_ok_and(|empty| empty == bare)
}

/// What a record says.
pub fn recorded(file: &str, text: &str) -> Result<Asked> {
    let r = read(file, text)?;
    Ok(Asked {
        proposers: r.proposal.map(|p| p.accounts).unwrap_or_default(),
        approvals: r
            .approvals
            .into_iter()
            .map(|a| Given {
                account: a.account,
                change: Some(a.change),
                program: false,
            })
            .collect(),
        ignored: Vec::new(),
    })
}

/// The approvals among the reviews of a pull request, as GitHub's API gives
/// them (`GET /repos/{owner}/{repo}/pulls/{n}/reviews`, one page or the list
/// of its pages): the last word of each account, when it approves the commit
/// `at`. An approval of a commit before is of another change.
pub fn reviewed(file: &str, text: &str, at: &str) -> Result<Asked> {
    let wrong = |e: String| Error::unread(format!("{file}: {e}"));
    if at.len() < 40 || !at.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::Misuse(format!(
            "{at:?} is not the whole name of a commit"
        )));
    }
    let value: Value = serde_json::from_str(text).map_err(|e| wrong(e.to_string()))?;
    let not = || wrong("it is not a list of reviews of GitHub".into());
    let mut reviews = Vec::new();
    for x in value.as_array().ok_or_else(not)? {
        match x {
            Value::Array(page) => reviews.extend(page),
            other => reviews.push(other),
        }
    }
    let mut last: Vec<(String, &Value)> = Vec::new();
    // GitHub lists them in the order they were given.
    for r in reviews {
        let state = r["state"].as_str().ok_or_else(not)?;
        if !["APPROVED", "CHANGES_REQUESTED", "DISMISSED"].contains(&state) {
            continue;
        }
        // An account that is no more.
        let Some(login) = r["user"]["login"].as_str() else {
            continue;
        };
        last.retain(|(l, _)| account(l) != account(login));
        last.push((login.to_string(), r));
    }
    let mut out = Asked::default();
    for (login, r) in last {
        if r["state"] != "APPROVED" {
            continue;
        }
        let commit = r["commit_id"].as_str().unwrap_or_default();
        if commit.eq_ignore_ascii_case(at) {
            out.approvals.push(Given {
                program: r["user"]["type"] == "Bot",
                account: login,
                change: None,
            });
        } else {
            let short: String = commit.chars().take(12).collect();
            out.ignored.push((
                login,
                format!("approved the commit {short}, and the change is another since"),
            ));
        }
    }
    Ok(out)
}

fn slot(class: &str, feature: &str, value: Datum) -> Slot {
    Slot {
        feature: format!("{class}.{feature}"),
        value,
    }
}

fn said(value: &str) -> Datum {
    Datum::TextDatum {
        value: value.to_string(),
    }
}

/// The record as text, read again before it is given.
fn written(file: &str, r: &Record) -> Result<String> {
    let because = |class: &str, b: &Option<String>| {
        let b = b
            .as_deref()
            .map(|b| b.split_whitespace().collect::<Vec<_>>().join(" "));
        b.map(|b| slot(class, "because", said(&b)))
    };
    let mut instances = Vec::new();
    if let Some(p) = &r.proposal {
        let accounts = p.accounts.iter().map(|a| said(a)).collect();
        let mut slots = vec![
            slot("Proposal", "change", said(&p.change)),
            slot("Proposal", "accounts", Datum::ListDatum { items: accounts }),
        ];
        slots.extend(because("Proposal", &p.because));
        instances.push(Instance {
            class: "Proposal".into(),
            name: "Proposed".into(),
            description: None,
            slots,
        });
    }
    for a in &r.approvals {
        let mut slots = vec![
            slot("Approval", "change", said(&a.change)),
            slot("Approval", "account", said(&a.account)),
        ];
        slots.extend(because("Approval", &a.because));
        // `ByAda`, told from another account of the same letters.
        let mut letters = a.account.chars().filter(char::is_ascii_alphanumeric);
        let first = letters.next().map(|c| c.to_ascii_uppercase());
        let name: String = "By".chars().chain(first).chain(letters).collect();
        let mut one = name.clone();
        let mut n = 1;
        while instances.iter().any(|i: &Instance| i.name == one) {
            n += 1;
            one = format!("{name}{n}");
        }
        instances.push(Instance {
            class: "Approval".into(),
            name: one,
            description: None,
            slots,
        });
    }
    let mut text = format!("Model {}, version 1, uses Ownership.\n", r.model.name);
    for i in &instances {
        let t = tuml::instance_text(i).map_err(Error::unread)?;
        text += &format!("\n{}\n", t.trim_end());
    }
    read(file, &text)?;
    Ok(text)
}

/// The name of the record in a file: its own words, as a model's.
fn name_of(file: &str) -> String {
    let stem = file.rsplit(['/', '\\']).next().unwrap_or_default();
    let words = stem
        .trim_end_matches(".tuml")
        .split(|c: char| !c.is_ascii_alphanumeric());
    let name: String = words
        .flat_map(|w| {
            let mut w = w.chars();
            w.next()
                .map(|c| c.to_ascii_uppercase())
                .into_iter()
                .chain(w)
        })
        .collect();
    match name.chars().next() {
        Some(c) if c.is_ascii_uppercase() => name,
        _ => format!("Record{name}"),
    }
}

/// `file` with the proposal of a change, and how many approvals of another
/// change it held, which are dropped.
pub fn propose(
    (file, text): (&str, Option<&str>),
    digest: &str,
    by: &str,
    because: Option<&str>,
) -> Result<(String, usize)> {
    let held = text.map(|t| read(file, t)).transpose()?;
    let because = because.map(str::to_string);
    let (mut record, dropped) = match held {
        Some(r) if r.proposal.as_ref().is_some_and(|p| p.change == digest) => (r, 0),
        held => {
            let dropped = held.as_ref().map_or(0, |r| r.approvals.len());
            let head = format!("Model {}, version 1.\n", name_of(file));
            let fresh = Record {
                model: match held {
                    Some(r) => r.model,
                    None => tuml::parse(&head).map_err(Error::unread)?,
                },
                proposal: Some(Proposal {
                    change: digest.to_string(),
                    accounts: Vec::new(),
                    because: None,
                }),
                approvals: Vec::new(),
            };
            (fresh, dropped)
        }
    };
    let p = record.proposal.as_mut().expect("just given");
    if !p.accounts.iter().any(|a| account(a) == account(by)) {
        p.accounts.push(by.to_string());
    }
    p.because = because.or(p.because.take());
    Ok((written(file, &record)?, dropped))
}

/// `file` with one approval more, of the change proposed there.
pub fn approve(
    (file, text): (&str, &str),
    digest: &str,
    by: &str,
    because: Option<&str>,
    policy: &Policy,
) -> Result<String> {
    let mut record = read(file, text)?;
    let refuse = |why: String| Err(Error::Misuse(why));
    let Some(p) = &record.proposal else {
        return refuse(format!("{file} has no Proposal: `qed propose` writes it"));
    };
    if p.change != digest {
        return refuse(format!(
            "the change is not the one proposed in {file}: it was edited since, or the model or the policy changed. Look at it again, then `qed propose` it anew"
        ));
    }
    if p.accounts.iter().any(|a| account(a) == account(by)) {
        return refuse(format!(
            "{by} proposed this change, and nobody approves their own"
        ));
    }
    if policy.person(by).is_none() {
        return refuse(format!("the policy knows nobody with the account {by}"));
    }
    if record
        .approvals
        .iter()
        .any(|a| a.change == digest && account(&a.account) == account(by))
    {
        return refuse(format!("{by} has approved this change already"));
    }
    record.approvals.push(Approval {
        change: digest.to_string(),
        account: by.to_string(),
        because: because.map(str::to_string),
    });
    written(file, &record)
}
