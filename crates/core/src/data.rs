//! `qed read` and `qed edit`: a data file of a format of one's own, read by
//! the grammar that prints it into instances of its metamodel, and edited
//! with every part that does not change left byte for byte as it is (step
//! 50). The work is that of `qed_records`; here are the checks
//! before it, and the results as programs read them.

use std::sync::Arc;

use qed_model::ir::Model;
use qed_records::{Document, Edited, Edits, Reader, Referrer};
use serde_json::{Value, json};

use crate::contract::normalised;
use crate::gate::Tools;
use crate::outside::places::{self, Problems};
use crate::{Error, Result, Workspace, limits, outside};

/// The most dangling references that are told one by one.
const TOLD: usize = 10;

/// The grammar in `text`, called `file`, checked and ready to read texts
/// into instances of `model`.
pub fn reader(file: &str, text: &str, model: &Model, tools: &Tools<'_>) -> Result<Arc<Reader>> {
    let mut problems = Problems::of("Read".into());
    let grammar = outside::grammar_of(file, text, model, tools, &mut problems, false)?;
    problems.done()?;
    let grammar = grammar.ok_or_else(|| Error::unread(format!("{file} is no grammar")))?;
    Reader::new(&grammar, model).map_err(|all| {
        for (rule, why) in all {
            let line = places::of_rule(text, &rule);
            problems.own(file, line, 1, format!("{rule}: {why}"));
        }
        problems.error()
    })
}

/// A grammar and a metamodel by their names, each checked by its gate.
pub fn load(
    ws: &Workspace,
    grammar: &str,
    metamodel: &str,
    tools: &Tools<'_>,
) -> Result<Arc<Reader>> {
    let text = ws.text(metamodel)?;
    limits::nesting(metamodel, &text, false, outside::NESTING)?;
    let used = ws.used(metamodel, &text)?;
    let (model, map) = qed_model::tuml::parse_all_with(&text, &used)
        .map_err(|e| Error::unread_all(metamodel, &e))?;
    let model = qed_model::tuml::workspace::compose(&model, &used);
    let mut problems = Problems::of("Read".into());
    for d in tools.model(&model)?.unwrap_or_default() {
        let at = map.get(&d.element).map_or((1, 1), |p| (p.line, p.column));
        problems.gate(metamodel, at, &d);
    }
    problems.done()?;
    reader(grammar, &ws.text(grammar)?, &model, tools)
}

/// The text called `file`, read.
pub fn document(reader: &Arc<Reader>, file: &str, text: String) -> Result<Document> {
    reader.read(text).map_err(|all| {
        let mut problems = Problems::of("Read".into());
        for p in all {
            problems.at(file, p.line, p.column, "Read", p.message);
        }
        problems.error()
    })
}

/// What a text that reads should be looked at for, as warnings: records that
/// are not as their kind is written, or take the number of another, and references
/// that find no record they may refer to.
pub fn warnings(file: &str, d: &Document) -> Vec<Value> {
    let warning = |element: Option<&str>, message: String, at: Option<(u32, u32)>| {
        let mut one = json!({"rule": "Read", "severity": "warning", "message": message});
        if let Some(e) = element {
            one["element"] = e.into();
        }
        if let Some((line, column)) = at {
            one["location"] = json!({"file": file, "line": line, "column": column});
        }
        one
    };
    let mut out: Vec<Value> = Vec::new();
    for r in d.misfits().iter().take(TOLD) {
        if let Some(p) = d.misfit(*r as usize) {
            let who = d.id(*r as usize);
            let message = format!(
                "{} is kept as it is written, since it is not as its kind is written: {}",
                who.unwrap_or("a record"),
                p.message
            );
            out.push(warning(who, message, Some((p.line, p.column))));
        }
    }
    if d.misfits().len() > TOLD {
        let more = d.misfits().len() - TOLD;
        out.push(warning(
            None,
            format!("{more} more records are kept as they are written"),
            None,
        ));
    }
    for r in d.doubled().iter().take(TOLD) {
        let who = d.id(*r as usize);
        let message = format!(
            "two records are called {}: none is found by it",
            who.unwrap_or_default()
        );
        out.push(warning(who, message, Some(d.place(*r as usize))));
    }
    if d.doubled().len() > TOLD {
        let more = d.doubled().len() - TOLD;
        out.push(warning(
            None,
            format!("{more} more records take the identifier of another"),
            None,
        ));
    }
    let (told, all) = d.dangling(TOLD);
    out.extend(told.iter().map(|x| {
        let who = d.id(x.record).unwrap_or("a record");
        json!({
            "rule": "Read",
            "severity": "warning",
            "element": who,
            "message": match &x.found {
                None if d.is_doubled(&x.id) => {
                    format!("{who} refers to {}, by which two records are called", x.id)
                }
                None => format!("{who} refers to {}, which is no record", x.id),
                Some(c) => format!("{who} refers to {}, a {c}, which it may not", x.id),
            },
            "location": {"file": file, "line": x.line, "column": x.column},
        })
    }));
    if all > told.len() {
        out.push(json!({
            "rule": "Read",
            "severity": "warning",
            "message": format!("{} more references find no record", all - told.len()),
        }));
    }
    normalised(Value::Array(out))
}

/// Where each record is, and what it is, as canonical JSON written one record
/// at a time: a file may have millions.
pub fn write_positions(d: &Document, out: &mut dyn std::io::Write) -> std::io::Result<()> {
    let places = d.places();
    for (r, (line, column)) in places.iter().enumerate() {
        let span = d.span(r);
        let one = json!({
            "id": d.id(r),
            "class": d.class(r),
            "list": d.list(r),
            "line": line,
            "column": column,
            "from": span.start,
            "to": span.end,
        });
        let one = serde_json::to_string_pretty(&one)?.replace('\n', "\n  ");
        out.write_all(if r == 0 { b"[\n  " } else { b",\n  " })?;
        out.write_all(one.as_bytes())?;
    }
    out.write_all(if places.is_empty() { b"[]\n" } else { b"\n]\n" })
}

/// The records of these identifiers: each as an instance, where it is, and
/// who refers to it, `most` of them at most with how many there are.
pub fn records(d: &Document, ids: &[String], most: usize) -> Result<Value> {
    ids.iter()
        .map(|id| {
            let r = d
                .find(id)
                .ok_or_else(|| Error::Misuse(format!("no record is called {id}")))?;
            let referrers = d.referrers(r);
            let (line, column) = d.place(r);
            let one = |x: &Referrer<'_>| {
                json!({"id": d.id(x.record), "class": d.class(x.record), "through": x.through})
            };
            Ok(json!({
                "id": id,
                "list": d.list(r),
                "line": line,
                "column": column,
                "record": d.record(r),
                "referrers": referrers.iter().take(most).map(one).collect::<Vec<_>>(),
                "referrerCount": referrers.len(),
            }))
        })
        .collect()
}

/// The edits written in `text`, called `file`.
pub fn edits(file: &str, text: &str) -> Result<Edits> {
    serde_json::from_str(text).map_err(|e| {
        let mut p = Problems::of("Read".into());
        let at = |n: usize| u32::try_from(n).unwrap_or(1).max(1);
        p.at(file, at(e.line()), at(e.column()), "Read", e.to_string());
        p.error()
    })
}

/// `d`, called `file`, edited; or every reason why not.
pub fn edit(d: &Document, file: &str, edits: &Edits) -> Result<Edited> {
    d.edit(edits).map_err(|all| Error::Refused {
        message: all
            .iter()
            .map(|e| format!("{file}: {e}"))
            .collect::<Vec<_>>()
            .join("\n"),
        problems: normalised(
            all.iter()
                .map(|e| json!({"rule": "Edit", "message": e}))
                .collect(),
        ),
    })
}

/// What an edit did, beside the text it made: the numbers it gave, the
/// records it changed, and those that may no longer hold.
pub fn report(e: &Edited) -> Value {
    json!({
        "format": "qed.edit.v1",
        "named": e.named,
        "changed": e.changed,
        "removed": e.removed,
        "affected": e.affected,
        "unknown": e.unknown,
        "followed": e.followed,
        "passedOver": e.passed_over,
    })
}
