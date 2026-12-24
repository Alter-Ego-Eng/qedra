//! The command line as a model (step 56d): `model/self/commands.tuml` holds
//! every command of `qed` (its words, synopsis, arguments, flags, summary
//! and reference text) and every tool of the MCP server (description,
//! parameters, the command it runs). It is compiled in and read once; from
//! it come the usage `qed help` prints, the tools `qed mcp` lists, the
//! table of commands of `docs/guide/cli.md` and the table of tools of
//! `integrations/instructions.md` (`qed commands --docs FILE [--check]`).
//! The types are generated from the model's classes by the self cartridge
//! (`qed_model::commands`); the instances are decoded into them here. The
//! parser of the command line stays hand-written, and the tests keep it
//! equal to the model.

use std::sync::LazyLock;

use qed_model::commands::{Command, JsonShape, Parameter, Tool};
use qed_model::instances::Datum;
use qed_model::ir::{Expr, Model};
use serde_json::{Map, Value, json};

/// The model, compiled in.
const SOURCE: &str = include_str!("../../../model/self/commands.tuml");

/// A command with the description written for it (its reference text).
pub struct Entry {
    /// The instance's name (`LiftEdits`), by which the tests name it.
    #[cfg_attr(not(test), allow(dead_code))]
    pub name: String,
    pub description: String,
    pub command: Command,
}

struct Catalogue {
    commands: Vec<Entry>,
    tools: Vec<Tool>,
}

static CATALOGUE: LazyLock<Catalogue> =
    LazyLock::new(|| read(SOURCE).unwrap_or_else(|e| panic!("model/self/commands.tuml: {e}")));

/// The forms of the commands, in the order of the model.
pub fn commands() -> &'static [Entry] {
    &CATALOGUE.commands
}

/// The tools of the MCP server, in the order of the model.
pub fn tools() -> &'static [Tool] {
    &CATALOGUE.tools
}

fn read(text: &str) -> Result<Catalogue, String> {
    let model = qed_model::tuml::parse(text).map_err(|e| e.to_string())?;
    let mut commands = Vec::new();
    let mut tools = Vec::new();
    for i in &model.instances {
        match i.class.as_str() {
            "Command" => commands.push(Entry {
                name: i.name.clone(),
                description: i.description.clone().unwrap_or_default(),
                command: serde_json::from_value(object(&model, &i.name)?)
                    .map_err(|e| format!("{}: {e}", i.name))?,
            }),
            "Tool" => tools.push(
                serde_json::from_value(object(&model, &i.name)?)
                    .map_err(|e| format!("{}: {e}", i.name))?,
            ),
            _ => {}
        }
    }
    Ok(Catalogue { commands, tools })
}

/// An instance as the JSON its generated type reads: every attribute of
/// its class by name, the instances it names in full, an attribute not
/// written its initial value, none, or an empty list.
fn object(model: &Model, name: &str) -> Result<Value, String> {
    let i = model
        .instances
        .iter()
        .find(|i| i.name == name)
        .ok_or(format!("no instance {name}"))?;
    let class = model
        .classes
        .iter()
        .find(|c| c.id == i.class)
        .ok_or(format!("{name}: no class {}", i.class))?;
    let mut out = Map::new();
    for a in &class.attrs {
        let value = match i.slots.iter().find(|s| s.feature == a.id) {
            Some(s) => datum(model, &s.value)?,
            None if a.multiplicity.upper != Some(1) => json!([]),
            None => match &a.initial {
                Some(Expr::BoolLit { value }) => json!(value),
                Some(Expr::IntLit { value }) => json!(value),
                _ => Value::Null,
            },
        };
        out.insert(a.name.clone(), value);
    }
    Ok(Value::Object(out))
}

fn datum(model: &Model, d: &Datum) -> Result<Value, String> {
    Ok(match d {
        Datum::IntDatum { value } => json!(value),
        Datum::DecimalDatum { value } | Datum::TextDatum { value } => json!(value),
        Datum::BoolDatum { value } => json!(value),
        Datum::LiteralDatum { literal } => json!(literal.rsplit('.').next().unwrap_or_default()),
        Datum::ObjectDatum { instance } => object(model, instance)?,
        Datum::ListDatum { items } => Value::Array(
            items
                .iter()
                .map(|d| datum(model, d))
                .collect::<Result<_, _>>()?,
        ),
    })
}

/// Where the summaries start in `qed help`, and the width they fill.
const COLUMN: usize = 28;
const WIDTH: usize = 78;

/// Words of a text, filled into lines of at most `width` characters.
fn fill<'a>(words: impl Iterator<Item = &'a str>, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for w in words {
        match lines.last_mut() {
            Some(l) if l.len() + 1 + w.len() <= width => {
                l.push(' ');
                l.push_str(w);
            }
            _ => lines.push(w.to_string()),
        }
    }
    lines
}

/// The groups of a synopsis: split at spaces outside brackets, so a
/// line never breaks inside `[--model MODEL]`.
fn groups(synopsis: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0i32, 0);
    for (i, c) in synopsis.char_indices() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth -= 1,
            ' ' if depth == 0 => {
                if i > start {
                    out.push(&synopsis[start..i]);
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < synopsis.len() {
        out.push(&synopsis[start..]);
    }
    out
}

/// The usage `qed help` prints: each form of each command, then its
/// summary from column 28, on the same line when the form is short.
pub fn usage() -> String {
    let mut out = String::from("usage:\n");
    for e in commands() {
        let c = &e.command;
        let head = format!("  qed {} ", c.words);
        let mut lines = fill(groups(&c.synopsis).into_iter(), WIDTH - head.len());
        if lines.is_empty() {
            lines.push(String::new());
        }
        let indent = " ".repeat(head.len());
        let mut synopsis: Vec<String> = lines
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let first = if i == 0 { &head } else { &indent };
                format!("{first}{l}").trim_end().to_string()
            })
            .collect();
        let summary = fill(c.summary.split_whitespace(), WIDTH - COLUMN);
        let mut rest = summary.iter();
        if synopsis.len() == 1 && synopsis[0].len() < COLUMN {
            let line = &mut synopsis[0];
            if let Some(first) = rest.next() {
                *line = format!("{line:<COLUMN$}{first}");
            }
        }
        for l in synopsis {
            out.push_str(&l);
            out.push('\n');
        }
        for l in rest {
            out.push_str(&format!("{:COLUMN$}{l}\n", ""));
        }
    }
    out
}

/// The JSON Schema of one parameter of a tool.
fn property(p: &Parameter) -> Value {
    let mut m = Map::new();
    let string = json!("string");
    match p.shape {
        JsonShape::JsonText | JsonShape::JsonPath => {
            m.insert("type".into(), string);
        }
        JsonShape::JsonTruth => {
            m.insert("type".into(), json!("boolean"));
        }
        JsonShape::JsonCount => {
            m.insert("type".into(), json!("integer"));
        }
        JsonShape::JsonTexts | JsonShape::JsonPaths => {
            m.insert("type".into(), json!("array"));
            m.insert("items".into(), json!({"type": string}));
        }
    }
    if let Some(d) = &p.description {
        m.insert("description".into(), json!(d));
    }
    if !p.choices.is_empty() {
        m.insert("enum".into(), json!(p.choices));
    }
    if let Some(d) = &p.default {
        let value = match p.shape {
            JsonShape::JsonTruth => json!(d == "true"),
            JsonShape::JsonCount => d.parse::<i64>().map_or(json!(d), |n| json!(n)),
            _ => json!(d),
        };
        m.insert("default".into(), value);
    }
    if let Some(n) = p.minimum {
        m.insert("minimum".into(), json!(n));
    }
    Value::Object(m)
}

/// The tools as `tools/list` gives them: name, description and the JSON
/// Schema of their parameters.
pub fn tools_json() -> Value {
    Value::Array(
        tools()
            .iter()
            .map(|t| {
                let required: Vec<&str> = t
                    .parameters
                    .iter()
                    .filter(|p| p.required)
                    .map(|p| p.name.as_str())
                    .collect();
                let properties: Map<String, Value> = t
                    .parameters
                    .iter()
                    .map(|p| (p.name.clone(), property(p)))
                    .collect();
                json!({
                    "name": t.name,
                    "description": t.description,
                    "inputSchema": {"type": "object", "required": required, "properties": properties},
                })
            })
            .collect(),
    )
}

/// A cell of a Markdown table: one line, `|` escaped.
fn cell(text: &str) -> String {
    text.split('\n')
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "\\|")
}

/// The table of commands of `docs/guide/cli.md`.
pub fn markdown() -> String {
    let mut out = String::from("| Command | What it does |\n| --- | --- |\n");
    for e in commands() {
        let c = &e.command;
        let line = format!("qed {} {}", c.words, c.synopsis);
        out += &format!(
            "| `{}` | {} |\n",
            cell(line.trim_end()),
            cell(&e.description)
        );
    }
    out
}

/// The table of tools of `integrations/instructions.md`.
pub fn tools_markdown() -> String {
    let mut out = String::from("| Tool | Does |\n| --- | --- |\n");
    for t in tools() {
        out += &format!("| `{}` | {} |\n", t.name, cell(&t.summary));
    }
    out
}

/// A document with its sections between `<!-- qed commands -->` and
/// `<!-- end qed commands -->`, or `<!-- qed tools -->` and
/// `<!-- end qed tools -->`, written from the model.
pub fn update_docs(text: &str) -> Result<String, String> {
    let mut out = String::new();
    let mut rest = text;
    loop {
        let found = ["commands", "tools"]
            .into_iter()
            .filter_map(|what| {
                rest.find(&format!("<!-- qed {what} -->"))
                    .map(|i| (i, what))
            })
            .min();
        let Some((i, what)) = found else { break };
        let open = format!("<!-- qed {what} -->");
        let end = format!("<!-- end qed {what} -->");
        let after = i + open.len();
        let close = rest[after..]
            .find(&end)
            .ok_or(format!("no {end} after {open}"))?
            + after;
        out.push_str(&rest[..after]);
        out.push('\n');
        out.push_str(&if what == "commands" {
            markdown()
        } else {
            tools_markdown()
        });
        out.push_str(&end);
        rest = &rest[close + end.len()..];
    }
    out.push_str(rest);
    Ok(out)
}

/// `qed commands [--format text|json|markdown] [--docs FILE [--check]]`.
pub fn run(args: &[&str]) -> crate::Result<()> {
    let (mut format, mut docs, mut check) = ("text", None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match *a {
            "--format" => format = it.next().ok_or("--format needs a value")?,
            "--docs" => docs = Some(*it.next().ok_or("--docs needs a file")?),
            "--check" => check = true,
            other => return Err(format!("unexpected argument {other:?}").into()),
        }
    }
    if let Some(file) = docs {
        let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
        let updated = update_docs(&text).map_err(|e| format!("{file}: {e}"))?;
        if updated == text {
            return Ok(());
        }
        if check {
            return Err(format!(
                "{file}: the tables differ from model/self/commands.tuml; run `qed commands --docs {file}`"
            )
            .into());
        }
        std::fs::write(file, updated)?;
        println!("wrote {file}");
        return Ok(());
    }
    match format {
        "text" => print!("{}", usage()),
        "json" => println!("{}", serde_json::to_string_pretty(&tools_json())?),
        "markdown" => print!("{}", markdown()),
        other => {
            return Err(format!("unknown format {other:?}: use text, json or markdown").into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "commands_tests.rs"]
mod tests;
