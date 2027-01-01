//! `qed lsp`: a language server for `.tuml` models and `.tpatch` patches,
//! over standard input and output (JSON-RPC with `Content-Length` framing).
//! Any editor with a language-server client can use it; the VS Code
//! extension in `editors/vscode` is a thin wrapper.
//!
//! - Diagnostics as you type: every syntax error (the parser resumes at the
//!   next declaration), or the first name that does not resolve. On save, the
//!   Lean gate's diagnostics too, at the line of their element.
//! - Completion: exactly what the grammar allows at the cursor (the parser's
//!   own expected sets), with the names of the model (for a patch, of the
//!   workspace model it names).
//! - Hover: an element's kind, type and description. Go to definition, and an
//!   outline of the model's elements.
//!
//! The server only reads: it never edits a model.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use qed_model::ir::{Model, Severity};
use qed_model::tuml::{self, Expected, SourceMap, names};
use serde_json::{Value, json};

use crate::Result;

/// Read one message; `None` at the end of the input.
fn read_message(input: &mut impl BufRead) -> Result<Option<Value>> {
    let mut length = None;
    loop {
        let mut line = String::new();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length:") {
            length = Some(v.trim().parse::<usize>()?);
        }
    }
    let mut body = vec![0; length.ok_or("a message without Content-Length")?];
    input.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

fn write_message(out: &mut impl Write, v: &Value) -> Result<()> {
    let body = v.to_string();
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    out.flush()?;
    Ok(())
}

/// A document the editor has open.
struct Doc {
    path: PathBuf,
    text: String,
    patch: bool,
}

/// An element of a model, for hover, definition, completion and the outline.
struct Element {
    /// The name as written in the text (`alarm count`, `Pump`).
    text: String,
    id: String,
    kind: &'static str,
    detail: String,
    description: Option<String>,
}

fn elements(m: &Model) -> Vec<Element> {
    let mut out = Vec::new();
    // The kinds of text the model may name: its own, then qed's that it
    // does not declare again.
    let own = &m.formats;
    let shipped = qed_model::kinds::shipped().iter();
    let others = shipped.filter(|k| !own.iter().any(|f| f.id == k.id));
    for f in own.iter().chain(others) {
        let says = qed_model::tuml::format_text(f).unwrap_or_default();
        out.push(Element {
            text: qed_model::kinds::words(&f.name),
            id: f.id.clone(),
            kind: "kind of text",
            detail: says
                .split_once(" is ")
                .map_or(String::new(), |t| t.1.into()),
            description: f.description.clone(),
        });
    }
    for e in &m.enums {
        out.push(Element {
            text: e.name.clone(),
            id: e.id.clone(),
            kind: "enumeration",
            detail: format!(
                "one of {}",
                e.literals
                    .iter()
                    .map(|l| l.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            description: e.description.clone(),
        });
        for l in &e.literals {
            out.push(Element {
                text: l.name.clone(),
                id: l.id.clone(),
                kind: "value",
                detail: format!("a value of {}", e.name),
                description: l.description.clone(),
            });
        }
    }
    for c in &m.classes {
        out.push(Element {
            text: c.name.clone(),
            id: c.id.clone(),
            kind: "class",
            detail: format!("{} attributes", c.attrs.len()),
            description: c.description.clone(),
        });
        for a in &c.attrs {
            let range = a
                .range
                .as_ref()
                .map(|r| format!(" {}", r.text(a.decimals)))
                .unwrap_or_default();
            out.push(Element {
                text: names::words(&a.name),
                id: a.id.clone(),
                kind: "attribute",
                detail: format!("of {}: {}{range}", c.name, type_words(&a.r#type)),
                description: a.description.clone(),
            });
        }
        for r in &c.invariants {
            out.push(Element {
                text: names::words(&r.name),
                id: r.id.clone(),
                kind: "rule",
                detail: format!("for {}", c.name),
                description: r.description.clone(),
            });
        }
        if let Some(sm) = &c.statemachine {
            out.push(Element {
                text: sm.name.clone(),
                id: sm.id.clone(),
                kind: "state machine",
                detail: format!("for {}", c.name),
                description: sm.description.clone(),
            });
            for st in &sm.states {
                out.push(Element {
                    text: st.name.clone(),
                    id: st.id.clone(),
                    kind: "state",
                    detail: format!("of {} for {}", sm.name, c.name),
                    description: st.description.clone(),
                });
            }
            for t in &sm.transitions {
                for p in &t.event.params {
                    if !out
                        .iter()
                        .any(|e| e.kind == "parameter" && e.text == names::words(&p.name))
                    {
                        out.push(Element {
                            text: names::words(&p.name),
                            id: t.id.clone(),
                            kind: "parameter",
                            detail: format!(
                                "of {}: {}",
                                names::words(&t.event.name),
                                type_words(&p.r#type)
                            ),
                            description: None,
                        });
                    }
                }
            }
        }
    }
    for a in &m.associations {
        out.push(Element {
            text: a.name.clone(),
            id: a.id.clone(),
            kind: "association",
            detail: String::new(),
            description: a.description.clone(),
        });
    }
    out
}

fn type_words(t: &qed_model::ir::TypeRef) -> String {
    use qed_model::ir::{PrimType, TypeRef};
    match t {
        TypeRef::PrimTypeRef { prim } => match prim {
            PrimType::Bool => "boolean",
            PrimType::Int => "integer",
            PrimType::Decimal => "decimal",
            PrimType::String => "text",
            PrimType::Id => "identifier",
            PrimType::Moment => "moment",
            PrimType::Date => "date",
        }
        .to_string(),
        TypeRef::EnumTypeRef { target } | TypeRef::ClassTypeRef { target } => {
            names::last_segment(target).to_string()
        }
    }
}

/// The elements a kind of expected name stands for.
fn fits(kind: &str, e: &Expected) -> bool {
    match e {
        Expected::Upper(what) => {
            let what = what.as_str();
            if what.contains("state machine") {
                kind == "state machine"
            } else if what.contains("state") {
                kind == "state"
            } else if what.contains("enumeration value") {
                kind == "value"
            } else if what.contains("type") || what.contains("class") {
                matches!(kind, "class" | "enumeration")
            } else {
                matches!(
                    kind,
                    "class" | "enumeration" | "association" | "value" | "state"
                )
            }
        }
        Expected::Name(what) => {
            if what.contains("kind of text") {
                kind == "kind of text"
            } else if what.contains("parameter") && !what.contains("attribute") {
                kind == "parameter"
            } else {
                matches!(kind, "attribute" | "parameter")
            }
        }
        _ => false,
    }
}

/// LSP positions count UTF-16 code units from 0; qed's count characters from 1.
fn lsp_position(text: &str, line: u32, column: u32) -> Value {
    let l = text
        .lines()
        .nth(line.saturating_sub(1) as usize)
        .unwrap_or("");
    let character: usize = l
        .chars()
        .take(column.saturating_sub(1) as usize)
        .map(char::len_utf16)
        .sum();
    json!({"line": line.saturating_sub(1), "character": character})
}

/// The 1-based character column of an LSP position.
fn qed_column(text: &str, line: u32, character: u32) -> u32 {
    let l = text.lines().nth(line as usize).unwrap_or("");
    let mut units = 0;
    let mut col = 1;
    for c in l.chars() {
        if units >= character as usize {
            break;
        }
        units += c.len_utf16();
        col += 1;
    }
    col
}

/// The range of the word starting at a qed position.
fn word_range(text: &str, line: u32, column: u32) -> Value {
    let l = text
        .lines()
        .nth(line.saturating_sub(1) as usize)
        .unwrap_or("");
    let len = l
        .chars()
        .skip(column.saturating_sub(1) as usize)
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .count()
        .max(1) as u32;
    json!({
        "start": lsp_position(text, line, column),
        "end": lsp_position(text, line, column + len),
    })
}

fn uri_to_path(uri: &str) -> PathBuf {
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = raw.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            // `get`: what follows may be no escape, and end inside a letter.
            && let Some(digits) = raw.get(i + 1..i + 3)
            && let Ok(b) = u8::from_str_radix(digits, 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&out).into_owned())
}

fn path_to_uri(p: &Path) -> String {
    let mut s = String::from("file://");
    for b in p.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

struct Server {
    root: Option<PathBuf>,
    docs: BTreeMap<String, Doc>,
    /// The last model of each document that parsed (for names while typing).
    models: BTreeMap<String, (Model, SourceMap)>,
}

impl Server {
    /// The model whose names a document uses, and where it is written: the
    /// document itself, or for a patch the workspace model it names.
    fn model_for(&self, uri: &str) -> Option<(Model, SourceMap, String, String)> {
        let doc = self.docs.get(uri)?;
        if !doc.patch {
            let (m, map) = self.models.get(uri)?;
            return Some((m.clone(), map.clone(), uri.to_string(), doc.text.clone()));
        }
        let name = tuml::header_name(&doc.text)?;
        // An open model first, then the workspace.
        for (u, d) in &self.docs {
            if !d.patch
                && tuml::header_name(&d.text) == Some(name)
                && let Some((m, map)) = self.models.get(u)
            {
                return Some((m.clone(), map.clone(), u.clone(), d.text.clone()));
            }
        }
        let root = self
            .root
            .clone()
            .or_else(|| doc.path.parent().map(Path::to_path_buf))?;
        find_model(&root, name, 4).and_then(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            let (m, map) = tuml::parse_located(&text).ok()?;
            Some((m, map, path_to_uri(&p), text))
        })
    }

    fn diagnostics(&mut self, uri: &str, with_gate: bool) -> Value {
        let Some(doc) = self.docs.get(uri) else {
            return json!([]);
        };
        let text = doc.text.clone();
        let problems = if doc.patch {
            tuml::patch_problems(&text)
        } else {
            tuml::problems(&text)
        };
        let model = if problems.is_empty() {
            None
        } else {
            self.model_for(uri).map(|(m, ..)| m)
        };
        let mut out: Vec<Value> = problems
            .iter()
            .map(|e| {
                json!({
                    "range": word_range(&text, e.pos.line, e.pos.column),
                    "severity": 1,
                    "source": "qed",
                    "message": e.message,
                    "data": {"fixes": fixes(&text, e, model.as_ref())},
                })
            })
            .collect();
        // Hints (step 29c): a shorter canonical phrase, offered as a fix.
        for h in tuml::hints(&text, doc.patch) {
            let start = lsp_position(&text, h.pos.line, h.pos.column);
            let end = lsp_position(&text, h.pos.line, h.pos.column + h.len.unwrap_or(1));
            let fixes = h.len.map_or_else(Vec::new, |_| {
                vec![json!({
                    "title": format!("Write \"{}\"", h.canonical),
                    "preferred": true,
                    "edit": {"range": {"start": start, "end": end}, "newText": h.canonical},
                })]
            });
            out.push(json!({
                "range": {"start": start, "end": end},
                "severity": 4,
                "source": "qed",
                "message": h.message(),
                "data": {"fixes": fixes},
            }));
        }
        if problems.is_empty()
            && !doc.patch
            && let Ok(parsed) = tuml::parse_located(&text)
        {
            if with_gate {
                out.extend(gate_diagnostics(&parsed.0, &parsed.1, &text));
            }
            self.models.insert(uri.to_string(), parsed);
        }
        json!(out)
    }

    fn completion(&self, uri: &str, line: u32, character: u32) -> Value {
        let Some(doc) = self.docs.get(uri) else {
            return json!([]);
        };
        let column = qed_column(&doc.text, line, character);
        let expected = tuml::expected_at(&doc.text, line + 1, column, doc.patch);
        let elements = self
            .model_for(uri)
            .map(|(m, ..)| elements(&m))
            .unwrap_or_default();
        let mut items = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for e in &expected {
            match e {
                Expected::Word(w) => {
                    if seen.insert(w.clone()) {
                        items.push(json!({"label": w, "kind": 14}));
                    }
                }
                Expected::Upper(_) | Expected::Name(_) => {
                    for el in elements.iter().filter(|el| fits(el.kind, e)) {
                        if seen.insert(el.text.clone()) {
                            items.push(json!({
                                "label": el.text,
                                "kind": completion_kind(el.kind),
                                "detail": format!("{} {}", el.kind, el.detail),
                                "documentation": el.description.clone().unwrap_or_default(),
                            }));
                        }
                    }
                }
                Expected::Symbol(_) | Expected::End => {}
            }
        }
        json!(items)
    }

    /// The element named at a cursor: the longest name of the model written
    /// across it.
    fn element_at(
        &self,
        uri: &str,
        line: u32,
        character: u32,
    ) -> Option<(Element, SourceMap, String, String)> {
        let doc = self.docs.get(uri)?;
        let (m, map, model_uri, model_text) = self.model_for(uri)?;
        let l = doc.text.lines().nth(line as usize)?;
        let column = qed_column(&doc.text, line, character) as usize - 1;
        let chars: Vec<char> = l.chars().collect();
        let mut best: Option<Element> = None;
        for el in elements(&m) {
            let name: Vec<char> = el.text.chars().collect();
            let mut start = 0;
            while start + name.len() <= chars.len() {
                let end = start + name.len();
                let bounded = (start == 0 || !chars[start - 1].is_alphanumeric())
                    && (end == chars.len() || !chars[end].is_alphanumeric());
                let here =
                    bounded && chars[start..end] == name[..] && start <= column && column <= end;
                if here && best.as_ref().is_none_or(|b| b.text.len() < el.text.len()) {
                    best = Some(el);
                    break;
                }
                start += 1;
            }
        }
        best.map(|b| (b, map, model_uri, model_text))
    }

    fn hover(&self, uri: &str, line: u32, character: u32) -> Value {
        match self.element_at(uri, line, character) {
            Some((el, ..)) => {
                let mut md = format!("**{}** ({}) {}\n\n`{}`", el.text, el.kind, el.detail, el.id);
                if let Some(d) = el.description {
                    md.push_str("\n\n");
                    md.push_str(&d);
                }
                json!({"contents": {"kind": "markdown", "value": md}})
            }
            None => Value::Null,
        }
    }

    fn definition(&self, uri: &str, line: u32, character: u32) -> Value {
        let Some((el, map, model_uri, model_text)) = self.element_at(uri, line, character) else {
            return Value::Null;
        };
        let Some(pos) = map.get(&el.id) else {
            return Value::Null;
        };
        json!({"uri": model_uri, "range": word_range(&model_text, pos.line, pos.column)})
    }

    fn symbols(&self, uri: &str) -> Value {
        let (Some(doc), Some((m, map))) = (self.docs.get(uri), self.models.get(uri)) else {
            return json!([]);
        };
        let items: Vec<Value> = elements(m)
            .into_iter()
            .filter(|e| e.kind != "parameter")
            .filter_map(|e| {
                let pos = map.get(&e.id)?;
                let range = word_range(&doc.text, pos.line, pos.column);
                Some(json!({
                    "name": e.text,
                    "detail": format!("{} {}", e.kind, e.detail),
                    "kind": symbol_kind(e.kind),
                    "location": {"uri": uri, "range": range},
                    "containerName": e.id.rsplit_once('.').map(|(p, _)| p).unwrap_or(""),
                }))
            })
            .collect();
        json!(items)
    }
}

/// The quick fixes of a diagnostic, sent back by the editor with it.
fn code_actions(uri: &str, diagnostics: &Value) -> Value {
    let mut out = Vec::new();
    for d in diagnostics.as_array().into_iter().flatten() {
        for f in d["data"]["fixes"].as_array().into_iter().flatten() {
            out.push(json!({
                "title": f["title"],
                "kind": "quickfix",
                "diagnostics": [d],
                "isPreferred": f["preferred"].as_bool().unwrap_or(false),
                "edit": {"changes": {uri: [f["edit"]]}},
            }));
        }
    }
    json!(out)
}

/// Edit distance between two names, ignoring case.
fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.to_lowercase().chars().collect();
    let b: Vec<char> = b.to_lowercase().chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// The text between the first pair of double quotes, or after `prefix`.
fn named<'a>(message: &'a str, prefix: &str) -> Option<&'a str> {
    message.strip_prefix(prefix).map(str::trim)
}

/// Quick fixes for a problem, as edits of the text:
/// - rewrite a refused phrase as the clause the language reads (step 37c);
/// - insert the only word or symbol the grammar allows here;
/// - replace an unknown name with the nearest name of the right kind;
/// - add the missing term to the model: a state to its machine, an
///   attribute to its class.
fn fixes(text: &str, e: &tuml::Error, model: Option<&Model>) -> Vec<Value> {
    let (line, column) = (e.pos.line, e.pos.column);
    let at = |len: u32, new: String| {
        json!({
            "range": {
                "start": lsp_position(text, line, column),
                "end": lsp_position(text, line, column + len),
            },
            "newText": new,
        })
    };
    let mut out = Vec::new();
    // A refused phrase rewritten in the language, when the rewrite reads
    // (step 37c).
    if !e.pos.patch
        && let Some(f) = tuml::fitting::rewrite(text, line, column, Some(crate::lexicon()))
    {
        out.push(json!({
            "title": format!("Rewrite as \"{}\"", f.text),
            "preferred": true,
            "edit": {
                "range": {
                    "start": lsp_position(text, f.pos.line, f.pos.column),
                    "end": lsp_position(text, f.pos.line, f.pos.column + f.len),
                },
                "newText": f.text,
            },
        }));
    }
    if let [only] = e.expected.as_slice() {
        let here: Vec<char> = text
            .lines()
            .nth(line.saturating_sub(1) as usize)
            .unwrap_or("")
            .chars()
            .collect();
        let c = column.saturating_sub(1) as usize;
        let before = c > 0 && here.get(c - 1).is_some_and(|ch| !ch.is_whitespace());
        let after = here.get(c).is_some_and(|ch| ch.is_alphanumeric());
        let word = match only {
            Expected::Word(w) => Some(format!(
                "{}{w}{}",
                if before { " " } else { "" },
                if after { " " } else { "" }
            )),
            Expected::Symbol(s) => Some((*s).to_string()),
            _ => None,
        };
        if let Some(w) = word {
            out.push(json!({
                "title": format!("Insert \"{}\"", w.trim()),
                "preferred": out.is_empty(),
                "edit": at(0, w),
            }));
        }
    }
    let m = e.message.as_str();
    let all = model.map(elements).unwrap_or_default();
    let (unknown, kinds, owner): (Option<&str>, &[&str], Option<&str>) =
        if let Some(n) = named(m, "unknown state") {
            (Some(n), &["state"], None)
        } else if let Some(n) = named(m, "unknown class") {
            (Some(n), &["class"], None)
        } else if let Some(n) = named(m, "unknown type") {
            (Some(n), &["class", "enumeration"], None)
        } else if let Some(n) = m.strip_suffix(" is not a value of any enumeration") {
            (Some(n), &["value"], None)
        } else if let Some((class, rest)) = m.split_once(" has no attribute \"") {
            (
                rest.split('"').next(),
                &["attribute", "parameter"],
                Some(class),
            )
        } else {
            (None, &[], None)
        };
    let Some(unknown) = unknown else {
        return out;
    };
    let len = unknown.chars().count() as u32;
    if e.unknown.is_some() {
        // The reader knows the names in scope, of the right kind.
        for f in tuml::fix::fixes(e).iter().filter(|f| f.len > 0) {
            out.push(json!({
                "title": format!("Change to \"{}\"", f.text),
                "preferred": out.is_empty()
                    && f.applicability == tuml::fix::Applicability::MachineApplicable,
                "edit": at(f.len, f.text.clone()),
            }));
        }
    }
    let mut near: Vec<(usize, &Element)> = all
        .iter()
        .filter(|el| kinds.contains(&el.kind))
        .filter(|el| {
            owner
                .is_none_or(|o| el.detail.starts_with(&format!("of {o}")) || el.kind == "parameter")
        })
        .map(|el| (distance(unknown, &el.text), el))
        .filter(|(d, el)| *d > 0 && *d <= 2.max(el.text.len() / 4))
        .collect();
    near.sort_by_key(|(d, el)| (*d, el.text.clone()));
    near.dedup_by(|a, b| a.1.text == b.1.text);
    for (_, el) in near.iter().take(if e.unknown.is_some() { 0 } else { 3 }) {
        out.push(json!({
            "title": format!("Change to \"{}\"", el.text),
            "preferred": out.is_empty(),
            "edit": at(len, el.text.clone()),
        }));
    }
    let lines: Vec<&str> = text.lines().collect();
    if kinds == ["state"] {
        // The states line of the machine this transition belongs to.
        if let Some((n, l)) = lines[..(line as usize).min(lines.len())]
            .iter()
            .enumerate()
            .rev()
            .find(|(_, l)| l.trim_start().starts_with("- states:"))
        {
            let end = l.chars().count() as u32 + 1;
            out.push(json!({
                "title": format!("Add the state {unknown} to the state machine"),
                "edit": {
                    "range": {
                        "start": lsp_position(text, n as u32 + 1, end),
                        "end": lsp_position(text, n as u32 + 1, end),
                    },
                    "newText": format!(", {unknown}"),
                },
            }));
        }
    }
    if let Some(class) = owner {
        // After the last line of the class's attribute list.
        let header = [format!("A {class} has:"), format!("An {class} has:")];
        if let Some(h) = lines
            .iter()
            .position(|l| header.iter().any(|x| l.starts_with(x.as_str())))
        {
            let last = lines[h + 1..]
                .iter()
                .take_while(|l| l.starts_with(' '))
                .count()
                + h;
            let end = lines[last].chars().count() as u32 + 1;
            out.push(json!({
                "title": format!("Add the attribute \"{unknown}\" to {class} (an integer: change the type if needed)"),
                "edit": {
                    "range": {
                        "start": lsp_position(text, last as u32 + 1, end),
                        "end": lsp_position(text, last as u32 + 1, end),
                    },
                    "newText": format!("\n  - {unknown}: integer"),
                },
            }));
        }
    }
    out
}

fn completion_kind(kind: &str) -> u32 {
    match kind {
        "class" => 7,
        "enumeration" => 13,
        "value" => 20,
        "attribute" => 5,
        "parameter" => 6,
        "state" | "state machine" => 22,
        _ => 18,
    }
}

fn symbol_kind(kind: &str) -> u32 {
    match kind {
        "class" => 5,
        "enumeration" => 10,
        "value" => 22,
        "attribute" => 8,
        "rule" => 14,
        "state machine" | "state" => 23,
        "association" => 9,
        _ => 13,
    }
}

/// A `.tuml` file under `dir` (to `depth` levels) whose model is `name`.
fn find_model(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in &entries {
        if p.extension().is_some_and(|e| e == "tuml")
            && let Ok(text) = std::fs::read_to_string(p)
            && tuml::header_name(&text) == Some(name)
            && text.starts_with("Model ")
        {
            return Some(p.clone());
        }
    }
    if depth == 0 {
        return None;
    }
    entries
        .iter()
        .filter(|p| {
            p.is_dir()
                && !p.file_name().is_some_and(|n| {
                    n.to_string_lossy().starts_with('.') || n == "target" || n == "generated"
                })
        })
        .find_map(|p| find_model(p, name, depth - 1))
}

/// The Lean gate's diagnostics, at the lines of their elements. None if the
/// gate cannot run (it is optional in an editor).
fn gate_diagnostics(m: &Model, map: &SourceMap, text: &str) -> Vec<Value> {
    let Ok(diags) = crate::run_gate(m) else {
        return Vec::new();
    };
    diags
        .iter()
        .map(|d| {
            let pos = map.get(&d.element).copied().unwrap_or(tuml::Pos {
                line: 1,
                column: 1,
                patch: false,
            });
            let mut message = format!("{}: {}", d.rule, d.message);
            if let Some(h) = &d.hint {
                message.push_str(&format!("\nFix: {h}"));
            }
            json!({
                "range": word_range(text, pos.line, pos.column),
                "severity": if d.severity == Severity::Error { 1 } else { 2 },
                "source": "qed gate",
                "code": d.rule,
                "message": message,
            })
        })
        .collect()
}

const CAPABILITIES: &str = r#"{
  "textDocumentSync": {"openClose": true, "change": 1, "save": {"includeText": false}},
  "completionProvider": {"triggerCharacters": [" "]},
  "hoverProvider": true,
  "definitionProvider": true,
  "documentSymbolProvider": true,
  "codeActionProvider": {"codeActionKinds": ["quickfix"]}
}"#;

/// Run the server until the editor says `exit`.
pub fn run() -> Result<()> {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = std::io::stdout().lock();
    let mut server = Server {
        root: None,
        docs: BTreeMap::new(),
        models: BTreeMap::new(),
    };
    while let Some(msg) = read_message(&mut input)? {
        let method = msg["method"].as_str().unwrap_or_default().to_string();
        let params = &msg["params"];
        let uri = params["textDocument"]["uri"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let (line, character) = (
            params["position"]["line"].as_u64().unwrap_or(0) as u32,
            params["position"]["character"].as_u64().unwrap_or(0) as u32,
        );
        let result = match method.as_str() {
            "initialize" => {
                server.root = params["rootUri"].as_str().map(uri_to_path);
                Some(json!({
                    "capabilities": serde_json::from_str::<Value>(CAPABILITIES)?,
                    "serverInfo": {"name": "qed", "version": env!("CARGO_PKG_VERSION")},
                }))
            }
            "shutdown" => Some(Value::Null),
            "exit" => return Ok(()),
            "textDocument/didOpen" | "textDocument/didChange" | "textDocument/didSave" => {
                if method == "textDocument/didOpen" {
                    let text = params["textDocument"]["text"].as_str().unwrap_or_default();
                    let path = uri_to_path(&uri);
                    let patch = path.extension().is_some_and(|e| e == "tpatch");
                    server.docs.insert(
                        uri.clone(),
                        Doc {
                            path,
                            text: text.into(),
                            patch,
                        },
                    );
                } else if method == "textDocument/didChange"
                    && let (Some(doc), Some(text)) = (
                        server.docs.get_mut(&uri),
                        params["contentChanges"][0]["text"].as_str(),
                    )
                {
                    doc.text = text.to_string();
                }
                let with_gate = method != "textDocument/didChange";
                let diagnostics = server.diagnostics(&uri, with_gate);
                write_message(
                    &mut out,
                    &json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics",
                            "params": {"uri": uri, "diagnostics": diagnostics}}),
                )?;
                None
            }
            "textDocument/didClose" => {
                server.docs.remove(&uri);
                server.models.remove(&uri);
                None
            }
            "textDocument/completion" => Some(server.completion(&uri, line, character)),
            "textDocument/hover" => Some(server.hover(&uri, line, character)),
            "textDocument/definition" => Some(server.definition(&uri, line, character)),
            "textDocument/documentSymbol" => Some(server.symbols(&uri)),
            "textDocument/codeAction" => {
                Some(code_actions(&uri, &params["context"]["diagnostics"]))
            }
            _ if msg.get("id").is_some() => {
                write_message(
                    &mut out,
                    &json!({"jsonrpc": "2.0", "id": msg["id"],
                            "error": {"code": -32601, "message": format!("unsupported: {method}")}}),
                )?;
                None
            }
            _ => None,
        };
        if let (Some(r), Some(id)) = (result, msg.get("id")) {
            write_message(&mut out, &json!({"jsonrpc": "2.0", "id": id, "result": r}))?;
        }
    }
    Ok(())
}
