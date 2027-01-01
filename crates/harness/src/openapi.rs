//! `qed lift --openapi FILE --operations NAME...` (roadmap step 51c): the
//! operations of a service described by OpenAPI 3.1, and the types of a JSON
//! Schema (`--types`), lifted into a model: a class for each object, an
//! enumeration for each closed set of texts, an abstract class for each choice
//! told apart by `kind`, and an instance of `ServiceOperation` for each
//! operation (`model/self/application.tuml`). Only what is named and what it
//! leads to: a service may have hundreds of operations.
//!
//! What a model cannot say is never guessed. Where the service would refuse
//! the lack of it, the lift is refused; elsewhere it is left out. Each is
//! listed, with its place in the file. See `docs/guide/web-applications.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use qed_model::tuml::{self, syntax::RESERVED};
use serde_json::Value;

use crate::Result;

const USAGE: &str = "usage: qed lift --openapi FILE.json [--operations NAME...] [--types NAME...] [--model NAME] [--out MODEL.tuml]";

/// What a number of JavaScript holds exactly.
const EXACT: i64 = 9_007_199_254_740_991;

pub fn run(args: &[&str]) -> Result<()> {
    let (mut operations, mut types) = (Vec::new(), Vec::new());
    let (mut file, mut name, mut out) = (None, None, None);
    let mut list: Option<&mut Vec<&str>> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--operations" => list = Some(&mut operations),
            "--types" => list = Some(&mut types),
            "--model" => name = Some(*it.next().ok_or(USAGE)?),
            "--out" => out = Some(*it.next().ok_or(USAGE)?),
            a if a.starts_with("--") => return Err(USAGE.into()),
            a => match &mut list {
                Some(l) => l.push(a),
                None if file.is_none() => file = Some(a),
                None => return Err(USAGE.into()),
            },
        }
    }
    let file = file.ok_or(USAGE)?;
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let stem = Path::new(file).file_stem().and_then(|s| s.to_str());
    let name = name.map_or_else(|| class_name(stem.unwrap_or("Service")), str::to_string);
    let lifted = lift(&name, &text, &operations, &types).map_err(|e| format!("{file}: {e}"))?;
    for n in &lifted.notes {
        eprintln!("{file}: {n}");
    }
    match out {
        Some(out) => {
            std::fs::write(out, &lifted.model).map_err(|e| format!("{out}: {e}"))?;
            eprintln!("qed lift: {out} written, {} left out", lifted.notes.len());
        }
        None => print!("{}", lifted.model),
    }
    Ok(())
}

/// A model, and what of the file it does not say, each with its place.
#[derive(Debug)]
pub struct Lifted {
    pub model: String,
    pub notes: Vec<String>,
}

/// Why a value cannot be said.
type Said<T> = std::result::Result<T, String>;

/// Whether a value goes to the service, comes from it, or both: what is left
/// out of what comes is only not known, of what goes may be asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Out,
    Back,
}

struct Lift<'v> {
    root: &'v Value,
    /// Each class and enumeration written, in order.
    blocks: Vec<String>,
    /// The type each place of the file became.
    named: BTreeMap<String, (String, Way)>,
    taken: BTreeSet<String>,
    /// The names of the service that are not those of the model.
    wire: BTreeMap<String, String>,
    /// The value that is the key, for each class that is an entry of a map.
    entries: BTreeMap<String, String>,
    /// That value, for each list that the service writes as a map.
    keys: BTreeMap<String, String>,
    notes: BTreeSet<String>,
}

pub fn lift(name: &str, text: &str, operations: &[&str], types: &[&str]) -> Said<Lifted> {
    let root: Value = serde_json::from_str(text).map_err(|e| format!("it is no JSON: {e}"))?;
    if operations.is_empty() && types.is_empty() {
        return Err("say which operations (`--operations`) or types (`--types`)".into());
    }
    let mut l = Lift {
        root: &root,
        blocks: Vec::new(),
        named: BTreeMap::new(),
        taken: BTreeSet::new(),
        wire: BTreeMap::new(),
        entries: BTreeMap::new(),
        keys: BTreeMap::new(),
        notes: BTreeSet::new(),
    };
    let mut problems = Vec::new();
    let mut instances = Vec::new();
    for o in operations {
        match l.operation(o) {
            Ok(i) => instances.push(i),
            Err(e) => problems.push(e),
        }
    }
    for t in types {
        let place = ["#/components/schemas/", "#/$defs/"]
            .iter()
            .map(|p| format!("{p}{}", t.replace('~', "~0").replace('/', "~1")))
            .find(|p| at(&root, p).is_some());
        let made = place
            .ok_or_else(|| format!("no schema is called {t}"))
            .and_then(|p| l.reference(&p, Way::Out));
        if let Err(e) = made {
            problems.push(e);
        }
    }
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    let title = root["info"]["title"].as_str();
    let mut model = format!("Model {name}, version 1, uses Application.\n");
    let of = title.map_or(String::new(), |t| format!(" of {t}"));
    describe(
        &mut model,
        "",
        Some(&format!(
            "Operations and types{of}, lifted from its description (`qed lift --openapi`)."
        )),
    );
    for b in l.blocks.iter().chain(&instances) {
        let _ = write!(model, "\n{b}");
    }
    for (n, (element, name)) in l.wire.iter().enumerate() {
        let _ = write!(
            model,
            "\nThe WireName Name{} has:\n  - element: {}\n  - name: {}\n",
            n + 1,
            quoted(element),
            quoted(name)
        );
    }
    for (n, (list, key)) in l.keys.iter().enumerate() {
        let _ = write!(
            model,
            "\nThe WireKey Key{} has:\n  - element: {}\n  - value: {}\n",
            n + 1,
            quoted(list),
            quoted(key)
        );
    }
    // Written as qed writes it, and read by qed before anybody else.
    let own = tuml::workspace::shipped("Application").unwrap_or_default();
    let used = [tuml::parse(own).map_err(|e| e.to_string())?];
    let read = tuml::parse_with(&model, &used)
        .map_err(|e| format!("a fault of the lift, please report it: {e}\n{model}"))?;
    Ok(Lifted {
        model: tuml::print(&read).map_err(|e| e.to_string())?,
        notes: l.notes.into_iter().collect(),
    })
}

/// What a pointer of the file (`#/a/b`) is to.
fn at<'v>(root: &'v Value, pointer: &str) -> Option<&'v Value> {
    root.pointer(pointer.strip_prefix('#')?)
}

fn quoted(text: &str) -> String {
    let text = text.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", text.replace(['\n', '\r'], " "))
}

/// The lines of a description under an element.
fn describe(out: &mut String, indent: &str, text: Option<&str>) {
    let Some(text) = text else { return };
    for line in text.trim().lines() {
        let line = line.trim();
        let _ = match line {
            "" => writeln!(out, "{indent}>"),
            line => writeln!(out, "{indent}> {line}"),
        };
    }
}

/// The words of a name: `by_mm`, `byMm` and `By-mm` are `by`, `mm`.
fn words(name: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut before = ' ';
    for c in name.chars() {
        if !c.is_ascii_alphanumeric() {
            before = ' ';
            continue;
        }
        let begins = !before.is_ascii_alphanumeric()
            || (c.is_ascii_uppercase() && !before.is_ascii_uppercase());
        match all.last_mut() {
            Some(last) if !begins => last.push(c.to_ascii_lowercase()),
            _ => all.push(c.to_ascii_lowercase().to_string()),
        }
        before = c;
    }
    all
}

/// `widen-window` as a class or a value of an enumeration is named.
fn class_name(name: &str) -> String {
    let mut out: String = words(name)
        .iter()
        .map(|w| format!("{}{}", w[..1].to_ascii_uppercase(), &w[1..]))
        .collect();
    if !out.starts_with(|c: char| c.is_ascii_uppercase()) {
        out.insert(0, 'V');
    }
    out
}

/// A name as an attribute of a model, in words: a word of the language, or
/// one that is no word, gets another beside it.
fn attribute(name: &str) -> String {
    let words: Vec<String> = words(name)
        .into_iter()
        .map(|w| match RESERVED.contains(&w.as_str()) {
            true => format!("{w}x"),
            false => w,
        })
        .collect();
    match words.first() {
        Some(w) if w.starts_with(|c: char| c.is_ascii_lowercase()) => words.join(" "),
        _ => format!("value {}", words.join(" ")).trim_end().to_string(),
    }
}

fn identifier(words: &str) -> String {
    let id = class_name(words);
    format!("{}{}", id[..1].to_ascii_lowercase(), &id[1..])
}

fn integer(n: i64) -> String {
    match n < 0 {
        true => format!("negative {}", n.unsigned_abs()),
        false => n.to_string(),
    }
}

/// A bound as a model writes it, or none for one it cannot (`1e-9`).
fn bound(v: &Value) -> Option<String> {
    let text = v.as_number()?.to_string();
    let text = text.strip_suffix(".0").unwrap_or(&text);
    let plain = text.chars().all(|c| c.is_ascii_digit() || "-.".contains(c));
    let written = match text.strip_prefix('-') {
        Some(rest) => format!("negative {rest}"),
        None => text.to_string(),
    };
    plain.then_some(written)
}

impl<'v> Lift<'v> {
    fn note(&mut self, place: &str, what: &str) {
        self.notes.insert(format!("{place}: {what}"));
    }

    /// The operation with that `operationId`, or path, as an instance.
    fn operation(&mut self, wanted: &str) -> Said<String> {
        let paths = self.root["paths"].as_object();
        let mut found = Vec::new();
        for (path, all) in paths.into_iter().flatten() {
            for (method, o) in all.as_object().into_iter().flatten() {
                if o["operationId"] == wanted || path == wanted {
                    found.push((path, method, o));
                }
            }
        }
        let [(path, method, o)] = found[..] else {
            return Err(match found.len() {
                0 => format!("no operation is called {wanted}"),
                n => format!("{n} operations are called {wanted}: name one by its `operationId`"),
            });
        };
        if method != "post" && method != "get" {
            return Err(format!(
                "{wanted} is a `{}`: an application reads by `GET` and does everything else by `POST`",
                method.to_uppercase()
            ));
        }
        let place = format!(
            "#/paths/{}/{method}",
            path.replace('~', "~0").replace('/', "~1")
        );
        let id = self.free(&class_name(o["operationId"].as_str().unwrap_or(path)));
        let above = format!("#/paths/{}", path.replace('~', "~0").replace('/', "~1"));
        let accepts = self.taken_by(&[&above, &place], path, &id)?;
        let responses = o["responses"].as_object();
        let good = (responses.into_iter().flatten()).find(|(status, _)| status.starts_with('2'));
        let answers = match good {
            Some((status, _)) => self.body(
                &format!("{place}/responses"),
                status,
                &format!("{id}Answer"),
                Way::Back,
            )?,
            None => None,
        };
        let mut out = format!("The ServiceOperation {id} has:\n");
        describe(
            &mut out,
            "",
            o["summary"].as_str().or(o["description"].as_str()),
        );
        let _ = writeln!(out, "  - path: {}", quoted(path));
        if method == "get" {
            out += "  - reading: true\n";
        }
        for (name, class) in [("accepts", accepts), ("answers", answers)] {
            if let Some(class) = class {
                let _ = writeln!(out, "  - {name}: \"{class}\"");
            }
        }
        Ok(out)
    }

    /// The class of all an operation takes: the values in its path and in its
    /// query, which are declared for the operation or for all of its path, with
    /// those of its body.
    fn taken_by(&mut self, places: &[&str; 2], path: &str, id: &str) -> Said<Option<String>> {
        let name = format!("{id}Request");
        // By name, those of the operation instead of those of the path.
        let mut found: BTreeMap<&'v str, (String, &'v Value)> = BTreeMap::new();
        for place in places {
            let list = format!("{place}/parameters");
            let all = at(self.root, &list).and_then(Value::as_array);
            for (n, one) in all.into_iter().flatten().enumerate() {
                let (at, one) = match one["$ref"].as_str() {
                    Some(to) => (
                        to.to_string(),
                        at(self.root, to).ok_or_else(|| format!("{to} is not in the file"))?,
                    ),
                    None => (format!("{list}/{n}"), one),
                };
                let called = one["name"].as_str().unwrap_or_default();
                let must = one["required"] == true;
                match one["in"].as_str() {
                    Some("path" | "query") => {
                        found.insert(called, (at, one));
                    }
                    // The token against forged requests is one: the page sends
                    // it to each operation that does not only read.
                    Some(other) if must => self.note(
                        &at,
                        &format!("`{called}` in the {other} is required: `token header` names the only one a page sends"),
                    ),
                    _ => self.note(&at, &format!("`{called}` is not said")),
                }
            }
        }
        let placed = |name: &str| path.contains(&format!("{{{name}}}"));
        for part in path.split('{').skip(1) {
            let name = part.split('}').next().unwrap_or_default();
            if found.get(name).is_none_or(|(_, one)| one["in"] != "path") {
                return Err(format!(
                    "{}: `{{{name}}}` is no parameter of its path",
                    places[1]
                ));
            }
        }
        if found.is_empty() {
            return self.body(places[1], "requestBody", &name, Way::Out);
        }
        let class = self.free(&name);
        let mut names: BTreeSet<String> = BTreeSet::new();
        let mut body = String::new();
        for (called, (at, one)) in found {
            let must = placed(called) || one["required"] == true;
            let schema = &one["schema"];
            let of = format!("{class}{}", class_name(called));
            match self.value(&format!("{at}/schema"), schema, &of, Way::Out) {
                Ok((said, _))
                    if !said.starts_with("list of") && !schema["properties"].is_object() =>
                {
                    let name = attribute(called);
                    if !names.insert(name.clone()) {
                        return Err(format!("{at}: two values are called {name}"));
                    }
                    self.wire_name(&class, &name, called);
                    let optional = if must { "" } else { "optional " };
                    let _ = writeln!(body, "  - {name}: {optional}{said}");
                    let help = one["description"]
                        .as_str()
                        .or(schema["description"].as_str());
                    describe(&mut body, "    ", help);
                }
                Ok(_) if must => {
                    return Err(format!(
                        "{at}: a list or an object has no place in an address"
                    ));
                }
                Err(why) if must => return Err(why),
                Ok(_) => self.note(&at, "a list or an object in an address: left out"),
                Err(why) => self.note(&why, "left out"),
            }
        }
        let mut place = format!("{}/requestBody", places[1]);
        if let Some(to) = at(self.root, &place).and_then(|b| b["$ref"].as_str()) {
            place = to.to_string();
        }
        if at(self.root, &place)
            .is_some_and(|b| b["content"].as_object().is_some_and(|c| !c.is_empty()))
        {
            place += "/content/application~1json/schema";
            let mut schema =
                at(self.root, &place).ok_or_else(|| format!("{place}: it is no JSON"))?;
            while let Some(to) = schema["$ref"].as_str() {
                place = to.to_string();
                schema = at(self.root, to).ok_or_else(|| format!("{to} is not in the file"))?;
            }
            let of_body = schema["properties"].as_object();
            if of_body.is_none_or(|p| p.is_empty()) || choice(schema).is_some() {
                return Err(format!("{place}: it is no object with named values"));
            }
            if let Some(twice) = of_body
                .into_iter()
                .flatten()
                .map(|(k, _)| attribute(k))
                .find(|n| names.contains(n))
            {
                return Err(format!(
                    "{place}: `{twice}` is in the address and in the body"
                ));
            }
            body += &self.values(
                &place,
                schema,
                &class,
                Way::Out,
                false,
                &mut BTreeSet::new(),
            )?;
        }
        self.blocks
            .push(format!("{} {class} has:\n{body}", article(&class)));
        Ok(Some(class))
    }

    /// Keeps what the service calls a value, when the model does not.
    fn wire_name(&mut self, class: &str, name: &str, key: &str) {
        let id = identifier(name);
        if qed_model::naming::snake(&id) != *key {
            self.wire.insert(format!("{class}.{id}"), key.to_string());
        }
    }

    /// The class of the JSON of a body, if it has one.
    fn body(&mut self, place: &str, key: &str, name: &str, way: Way) -> Said<Option<String>> {
        let mut place = format!("{place}/{key}");
        let Some(mut body) = at(self.root, &place) else {
            return Ok(None);
        };
        if let Some(to) = body["$ref"].as_str() {
            place = to.to_string();
            body = at(self.root, to).ok_or_else(|| format!("{to} is not in the file"))?;
        }
        if body["content"].as_object().is_none_or(|c| c.is_empty()) {
            return Ok(None);
        }
        let place = format!("{place}/content/application~1json/schema");
        let Some(schema) = at(self.root, &place) else {
            return Err(format!("{place}: it is no JSON"));
        };
        match schema["$ref"].as_str() {
            Some(to) => self.reference(to, way).map(Some),
            None => self.class(&place, schema, name, way).map(Some),
        }
    }

    /// A name no other element has.
    fn free(&mut self, name: &str) -> String {
        let own = tuml::workspace::shipped("Application").unwrap_or_default();
        let used = |n: &str| own.contains(&format!(" {n} "));
        let mut name = name.to_string();
        while used(&name) || !self.taken.insert(name.clone()) {
            name.push('X');
        }
        name
    }

    /// The class a reference is to.
    fn reference(&mut self, to: &str, way: Way) -> Said<String> {
        let schema = at(self.root, to).ok_or_else(|| {
            format!("{to} is not in the file: another file or address is not followed")
        })?;
        let last = to.rsplit('/').next().unwrap_or(to);
        let name = class_name(&last.replace("~1", "/"));
        self.class(to, schema, &name, way)
    }

    /// The class, or the abstract class, of an object at a place.
    fn class(&mut self, place: &str, schema: &'v Value, name: &str, way: Way) -> Said<String> {
        if let Some((known, before)) = self.named.get(place).cloned() {
            if before == Way::Back && way == Way::Out {
                return Err(format!(
                    "{place}: it comes and it goes; name the operations that send it first"
                ));
            }
            return Ok(known);
        }
        if let Some((all, _)) = choice(schema) {
            return self.kinds(place, all, name, way);
        }
        let parts = self.parts(place, schema)?;
        let none = parts
            .iter()
            .all(|(_, part)| part["properties"].as_object().is_none_or(|p| p.is_empty()));
        if none && schema["additionalProperties"] != false {
            return Err(format!("{place}: it is no object with named values"));
        }
        let name = self.free(name);
        self.named.insert(place.into(), (name.clone(), way));
        let at = self.blocks.len();
        self.blocks.push(String::new());
        let mut seen = BTreeSet::new();
        let mut body = String::new();
        for (place, part) in parts {
            body += &self.values(&place, part, &name, way, false, &mut seen)?;
        }
        let mut out = match body.is_empty() {
            true => format!("{} {name} has no attributes.\n", article(&name)),
            false => format!("{} {name} has:\n", article(&name)),
        };
        describe(&mut out, "", schema["description"].as_str());
        self.blocks[at] = out + &body;
        Ok(name)
    }

    /// The object itself, or every part of an `allOf`: an object that has the
    /// values of each. A part that is a choice, or a value said in two parts,
    /// is not read.
    fn parts(&self, place: &str, schema: &'v Value) -> Said<Vec<(String, &'v Value)>> {
        let Some(all) = schema["allOf"].as_array() else {
            return Ok(vec![(place.to_string(), schema)]);
        };
        let mut parts = Vec::new();
        for (n, one) in all.iter().enumerate() {
            let (at_, part) = match one["$ref"].as_str() {
                Some(to) => (
                    to.to_string(),
                    at(self.root, to).ok_or_else(|| format!("{to} is not in the file"))?,
                ),
                None => (format!("{place}/allOf/{n}"), one),
            };
            if choice(part).is_some() || !part["allOf"].is_null() {
                return Err(format!(
                    "{at_}: a part of an `allOf` that is a choice or an `allOf` itself"
                ));
            }
            parts.push((at_, part));
        }
        if schema["properties"].is_object() {
            parts.push((place.to_string(), schema));
        }
        let mut keys = BTreeSet::new();
        for (_, part) in &parts {
            for key in part["properties"].as_object().into_iter().flatten() {
                if !keys.insert(key.0) {
                    return Err(format!(
                        "{place}: `{}` is said in two parts of its `allOf`",
                        key.0
                    ));
                }
            }
        }
        Ok(parts)
    }

    /// One of several objects, told apart by `kind`.
    fn kinds(&mut self, place: &str, all: &'v [Value], name: &str, way: Way) -> Said<String> {
        let name = self.free(name);
        self.named.insert(place.into(), (name.clone(), way));
        let mut head = format!("{} {name} is abstract.\n", article(&name));
        let described = at(self.root, place).and_then(|s| s["description"].as_str());
        describe(&mut head, "", described);
        self.blocks.push(head);
        for (n, one) in all.iter().enumerate() {
            let (place, schema) = match one["$ref"].as_str() {
                Some(to) => (
                    to.to_string(),
                    at(self.root, to).ok_or_else(|| format!("{to} is not in the file"))?,
                ),
                None => (format!("{place}/{n}"), one),
            };
            let said = &schema["properties"]["kind"];
            let kind = said["const"]
                .as_str()
                .or_else(|| match said["enum"].as_array() {
                    Some(only) if only.len() == 1 => only[0].as_str(),
                    _ => None,
                });
            let Some(kind) = kind else {
                return Err(format!(
                    "{place}: a choice between objects needs a `kind` with one value in each"
                ));
            };
            if self.named.contains_key(&place) {
                return Err(format!(
                    "{place}: a kind of a choice is used elsewhere too, which has no `kind`"
                ));
            }
            let class = self.free(&class_name(kind));
            self.named.insert(place.clone(), (class.clone(), way));
            if class != kind {
                self.wire.insert(class.clone(), kind.to_string());
            }
            let at = self.blocks.len();
            self.blocks.push(String::new());
            let body = self.values(&place, schema, &class, way, true, &mut BTreeSet::new())?;
            let mut out = format!("{} {class} is a kind of {name}", article(&class));
            out += if body.is_empty() {
                ".\n"
            } else {
                " and has:\n"
            };
            describe(&mut out, "", schema["description"].as_str());
            self.blocks[at] = out + &body;
        }
        Ok(name)
    }

    /// The attributes of an object, a line each with its description.
    fn values(
        &mut self,
        place: &str,
        schema: &'v Value,
        class: &str,
        way: Way,
        kind: bool,
        seen: &mut BTreeSet<String>,
    ) -> Said<String> {
        let mut out = String::new();
        let required = schema["required"].as_array();
        for (key, value) in schema["properties"].as_object().into_iter().flatten() {
            if kind && key == "kind" {
                continue;
            }
            let place = format!(
                "{place}/properties/{}",
                key.replace('~', "~0").replace('/', "~1")
            );
            let must = required.is_some_and(|r| r.iter().any(|x| x == key));
            let of = format!("{class}{}", class_name(key));
            match self.value(&place, value, &of, way) {
                Ok((said, optional)) => {
                    let mut name = attribute(key);
                    while !seen.insert(name.clone()) {
                        name += " again";
                    }
                    self.wire_name(class, &name, key);
                    let entry = said.rsplit(' ').next().and_then(|c| self.entries.get(c));
                    if let Some(held) = entry {
                        let list = format!("{class}.{}", identifier(&name));
                        self.keys.insert(list, held.clone());
                    }
                    let optional = (optional || !must) && !said.starts_with("list of");
                    let many = if optional { "optional " } else { "" };
                    let _ = writeln!(out, "  - {name}: {many}{said}");
                    describe(&mut out, "    ", described(value));
                }
                Err(why) if way == Way::Out && must => return Err(why),
                Err(why) => self.note(&why, "left out"),
            }
        }
        if schema["additionalProperties"].is_object() {
            self.note(place, "its values of any other name are not said");
        }
        for more in ["patternProperties", "if", "not", "dependentRequired"] {
            if !schema[more].is_null() {
                self.note(
                    place,
                    &format!("its `{more}` is not said: the service checks it"),
                );
            }
        }
        Ok(out)
    }

    /// The type of a value, and whether it may be null.
    fn value(
        &mut self,
        place: &str,
        schema: &'v Value,
        name: &str,
        way: Way,
    ) -> Said<(String, bool)> {
        if let Some(to) = schema["$ref"].as_str() {
            let target = at(self.root, to).ok_or_else(|| {
                format!("{to} is not in the file: another file or address is not followed")
            })?;
            let last = class_name(to.rsplit('/').next().unwrap_or(to));
            return self.value(to, target, &last, way);
        }
        // `X or null`, the three ways it is written.
        for key in ["anyOf", "oneOf"] {
            let Some(all) = schema[key].as_array() else {
                continue;
            };
            let some: Vec<usize> = (0..all.len())
                .filter(|n| all[*n]["type"] != "null")
                .collect();
            if let ([one], true) = (&some[..], some.len() < all.len()) {
                let (said, _) =
                    self.value(&format!("{place}/{key}/{one}"), &all[*one], name, way)?;
                return Ok((said, true));
            }
        }
        let (kind, null) = match &schema["type"] {
            Value::Array(all) => {
                let some: Vec<&str> = all.iter().filter_map(Value::as_str).collect();
                match some[..] {
                    [one, "null"] | ["null", one] => (one, true),
                    [one] => (one, false),
                    _ => return Err(format!("{place}: a value of one of several types")),
                }
            }
            Value::String(one) => (one.as_str(), false),
            _ if choice(schema).is_some()
                || schema["properties"].is_object()
                || schema["allOf"].is_array() =>
            {
                ("object", false)
            }
            _ => return Err(format!("{place}: a value of any type")),
        };
        let said = match kind {
            "boolean" => "boolean".to_string(),
            "integer" => self.whole(place, schema)?,
            "number" => self.fraction(place, schema),
            "string" => self.text(place, schema, name)?,
            "array" => {
                let items = &schema["items"];
                let (one, null) = self.value(&format!("{place}/items"), items, name, way)?;
                if null || one.starts_with("list of") {
                    return Err(format!("{place}: a list of lists, or of what may be null"));
                }
                self.list(place, &one, &schema["minItems"], &schema["maxItems"])
            }
            "object" => match self.entry(place, schema, name, way)? {
                Some(one) => {
                    let (least, most) = (&schema["minProperties"], &schema["maxProperties"]);
                    self.list(place, &one, least, most)
                }
                None => self.class(place, schema, name, way)?,
            },
            other => return Err(format!("{place}: a value of the type {other}")),
        };
        Ok((said, null))
    }

    /// A list of something, with how many there may be.
    fn list(&mut self, place: &str, one: &str, least: &Value, most: &Value) -> String {
        match (least.as_u64().unwrap_or(0), most.as_u64()) {
            (0, None) => format!("list of {one}"),
            (0, Some(most)) if most > 1 => format!("list of at most {most} {one}"),
            (least, Some(most)) if most > 1 => {
                format!("list of at least {least} and at most {most} {one}")
            }
            _ => {
                self.note(place, "the number of its values is not said");
                format!("list of {one}")
            }
        }
    }

    /// The class of the entries of a map: an object that holds others by names
    /// of any kind (`additionalProperties`). The name is a value of the entry.
    /// None for any other object.
    fn entry(
        &mut self,
        place: &str,
        schema: &'v Value,
        name: &str,
        way: Way,
    ) -> Said<Option<String>> {
        let held = &schema["additionalProperties"];
        let named = |s: &Value| s["properties"].as_object().is_some_and(|p| !p.is_empty());
        if named(schema) || schema["allOf"].is_array() {
            return Ok(None);
        }
        let (from, held) = match held["$ref"].as_str() {
            Some(to) => (
                to.to_string(),
                at(self.root, to).ok_or_else(|| format!("{to} is not in the file"))?,
            ),
            None => (format!("{place}/additionalProperties"), held),
        };
        if !named(held) && !held["allOf"].is_array() {
            return Ok(None);
        }
        // A class of its own: the object has no such name where it is no entry.
        let own = format!("{place}/additionalProperties as an entry");
        if let Some((known, before)) = self.named.get(&own).cloned() {
            if before == Way::Back && way == Way::Out {
                return Err(format!(
                    "{place}: it comes and it goes; name the operations that send it first"
                ));
            }
            return Ok(Some(known));
        }
        let parts = self.parts(&from, held)?;
        let taken = |key: &str| {
            let mut all = parts
                .iter()
                .filter_map(|(_, p)| p["properties"].as_object());
            all.any(|p| p.keys().any(|k| attribute(k) == key))
        };
        let key = ["name", "key", "name of the entry"]
            .into_iter()
            .find(|key| !taken(key))
            .ok_or_else(|| format!("{from}: no name is left for its key"))?;
        let class = self.free(name);
        self.named.insert(own, (class.clone(), way));
        let id = format!("{class}.{}", identifier(key));
        self.entries.insert(class.clone(), id);
        let at = self.blocks.len();
        self.blocks.push(String::new());
        let names = &schema["propertyNames"];
        let said = if names["enum"].is_array() || names["$ref"].is_string() {
            self.note(place, "which names it may hold is not said");
            "text".to_string()
        } else {
            self.text(&format!("{place}/propertyNames"), names, &class)?
        };
        let mut out = format!("{} {class} has:\n", article(&class));
        describe(&mut out, "", held["description"].as_str());
        let _ = writeln!(out, "  - {key}: {said}");
        describe(&mut out, "    ", Some("What the service holds it by."));
        let mut seen = BTreeSet::from([key.to_string()]);
        for (place, part) in parts {
            out += &self.values(&place, part, &class, way, false, &mut seen)?;
        }
        self.blocks[at] = out;
        Ok(Some(class))
    }

    fn whole(&mut self, place: &str, schema: &Value) -> Said<String> {
        let edge = |key: &str, beyond: &str, by: i64, else_: i64| {
            let open = schema[beyond].as_i64().map(|n| n.saturating_add(by));
            schema[key]
                .as_i64()
                .or(open)
                .unwrap_or(else_)
                .clamp(-EXACT, EXACT)
        };
        let least = edge("minimum", "exclusiveMinimum", 1, -EXACT);
        let most = edge("maximum", "exclusiveMaximum", -1, EXACT);
        if least > most {
            return Err(format!("{place}: no number is in its range"));
        }
        Ok(format!(
            "integer from {} to {}",
            integer(least),
            integer(most)
        ))
    }

    fn fraction(&mut self, place: &str, schema: &Value) -> String {
        let least = (bound(&schema["minimum"]).map(|b| format!("at least {b}")))
            .or(bound(&schema["exclusiveMinimum"]).map(|b| format!("greater than {b}")));
        let most = (bound(&schema["maximum"]).map(|b| format!("at most {b}")))
            .or(bound(&schema["exclusiveMaximum"]).map(|b| format!("less than {b}")));
        let given = ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"]
            .iter()
            .filter(|k| schema[**k].is_number())
            .count();
        if given > usize::from(least.is_some()) + usize::from(most.is_some()) {
            self.note(
                place,
                "a bound of its range is not said: the service checks it",
            );
        }
        let closed = |key: &str, open: &str| {
            let known = bound(&schema[key]);
            known.filter(|_| !schema[open].is_number())
        };
        if let (Some(from), Some(to)) = (
            closed("minimum", "exclusiveMinimum"),
            closed("maximum", "exclusiveMaximum"),
        ) {
            return format!("decimal from {from} to {to}");
        }
        let all: Vec<String> = [least, most].into_iter().flatten().collect();
        format!("decimal {}", all.join(" and "))
            .trim_end()
            .to_string()
    }

    fn text(&mut self, place: &str, schema: &Value, name: &str) -> Said<String> {
        if let Some(all) = schema["enum"].as_array() {
            let texts: Vec<&str> = all.iter().filter_map(Value::as_str).collect();
            let names: BTreeSet<String> = texts.iter().map(|t| class_name(t)).collect();
            if names.len() < all.len() || texts.iter().any(|t| words(t).is_empty()) {
                return Err(format!("{place}: values that no names tell apart"));
            }
            if let Some((known, _)) = self.named.get(place) {
                return Ok(known.clone());
            }
            let name = self.free(name);
            self.named
                .insert(place.to_string(), (name.clone(), Way::Out));
            for t in &texts {
                let value = class_name(t);
                if value != *t {
                    self.wire
                        .insert(format!("{name}.{value}"), (*t).to_string());
                }
            }
            let values: Vec<String> = texts.iter().map(|t| class_name(t)).collect();
            let mut out = format!(
                "{} {name} is one of: {}.\n",
                article(&name),
                values.join(", ")
            );
            describe(&mut out, "", schema["description"].as_str());
            self.blocks.push(out);
            return Ok(name);
        }
        match schema["format"].as_str() {
            Some("date-time") => return Ok("moment".into()),
            Some("date") => return Ok("date".into()),
            // A kind of text that qed ships (docs/guide/kinds-of-text.md).
            Some("email") => return Ok("email address".into()),
            Some(other) => self.note(place, &format!("its format `{other}` is not said")),
            None => {}
        }
        if !schema["pattern"].is_null() {
            self.note(place, "its pattern is not said: the service checks it");
        }
        let least = schema["minLength"].as_u64().filter(|n| *n > 0);
        Ok(match (least, schema["maxLength"].as_u64()) {
            (Some(a), Some(b)) if a == b => format!("text of exactly {a} characters"),
            (Some(a), Some(b)) => format!("text of at least {a} and at most {b} characters"),
            (Some(a), None) => format!("text of at least {a} characters"),
            (None, Some(b)) => format!("text of at most {b} characters"),
            (None, None) => "text".into(),
        })
    }
}

/// The objects a schema is one of, with the word that says so.
/// What a value's description says: its own, or that of the one thing it is
/// when it is that or null.
fn described(value: &Value) -> Option<&str> {
    value["description"].as_str().or_else(|| {
        let all = ["anyOf", "oneOf"]
            .iter()
            .find_map(|key| value[*key].as_array())?;
        let mut some = all.iter().filter(|one| one["type"] != "null");
        match (some.next(), some.next()) {
            (Some(one), None) => one["description"].as_str(),
            _ => None,
        }
    })
}

fn choice(schema: &Value) -> Option<(&[Value], &'static str)> {
    ["oneOf", "anyOf"]
        .into_iter()
        .find_map(|k| Some((schema[k].as_array()?.as_slice(), k)))
}

fn article(name: &str) -> &'static str {
    qed_model::naming::article(name, true)
}
