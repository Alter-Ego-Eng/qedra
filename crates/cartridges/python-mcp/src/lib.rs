//! The `python-mcp` cartridge: a Python server of the Model Context Protocol
//! (the official `mcp` SDK) that serves the model's operations as tools.
//!
//! Each bridge of the model (an operation known by its contract, implemented
//! by a library outside the model) becomes one tool:
//!
//! - its name is the operation's in snake case, its description the
//!   operation's `>` lines (required);
//! - each parameter is typed from the model, with its range (`minimum`,
//!   `maximum`), its unit, its length or the size of its list in the input
//!   schema, and a one-line description built from them;
//! - the call goes to the function of the same name in the Python module the
//!   profile names (`[mcp] library`), within the contract: arguments are
//!   checked before the call, a refusal (`None`) of an operation that `or
//!   refuses` is an input error, and a result outside the contract an error
//!   of the library.
//!
//! What the model does not say comes from the profile (`[mcp]`): the
//! library module, a wrapper module called around every tool (envelopes,
//! limits, dispatch belong to the team, not to qed), parameters added to
//! every tool for that wrapper, and per tool its effect (read-only, writer,
//! destructive), whether it reaches outside the server, and the library's own
//! names of the function and its keywords.
//!
//! Library operations with a body and operations of a class are not tools:
//! they are part of the model's behaviour, not of a library.

mod python;

use std::collections::BTreeSet;

use qed_cartridge_api::bounded::unsupported;
use qed_cartridge_api::targets;
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_mda::profile::{Mcp, McpEffect};
use qed_model::ir::{Model, Operation, Parameter, PrimType, TypeRef};

pub struct PythonMcp;

/// The oldest version of the `mcp` SDK whose `FastMCP.add_tool` takes
/// annotations.
const MCP_SDK: &str = ">=1.10,<2";

impl Cartridge for PythonMcp {
    fn id(&self) -> &'static str {
        "python-mcp"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["mcp"]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let model = input.model;
        let Some(settings) = input.settings.and_then(|p| p.mcp.as_ref()) else {
            return Err(unsupported(
                &model.name,
                "the MCP server needs an `[mcp]` section in the profile, naming at least the Python `library` that implements the operations",
            ));
        };
        let server = Server::new(model, settings)?;
        let package = server.package.clone();
        out.emit("pyproject.toml", python::pyproject(&server))?;
        out.emit(".gitignore", "__pycache__/\n*.egg-info/\n")?;
        out.emit(format!("{package}/__init__.py"), python::init(&server))?;
        out.emit(format!("{package}/__main__.py"), python::main_module())?;
        out.emit(format!("{package}/contract.py"), python::CONTRACT)?;
        out.emit(format!("{package}/tools.py"), python::tools(&server))?;
        out.emit(format!("{package}/server.py"), python::server(&server))?;
        Ok(())
    }
}

/// Everything the Python files are printed from.
pub(crate) struct Server {
    /// The model's name.
    pub model: String,
    pub version: i64,
    /// The server's name, as clients see it.
    pub name: String,
    /// The model's description: the server's instructions.
    pub instructions: String,
    /// The generated Python package (`calculator_mcp`).
    pub package: String,
    pub library: String,
    pub wrapper: Option<String>,
    pub options: Vec<Option_>,
    pub tools: Vec<Tool>,
}

/// A parameter added to every tool, given to the wrapper.
pub(crate) struct Option_ {
    pub name: String,
    pub description: String,
    pub values: Vec<String>,
    pub default: String,
}

pub(crate) struct Tool {
    pub name: String,
    pub title: String,
    pub description: String,
    /// The operation's name in the model.
    pub operation: String,
    /// The library's function.
    pub function: String,
    pub params: Vec<Value>,
    pub result: Value,
    pub refuses: bool,
    pub effect: McpEffect,
    pub open_world: bool,
}

/// What a value is, as JSON gives it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Integer,
    Number,
    Boolean,
    Text,
    Choice,
}

/// The contract of a parameter or of a result.
pub(crate) struct Value {
    /// The public name.
    pub name: String,
    /// The library's keyword.
    pub keyword: String,
    pub kind: Kind,
    pub unit: Option<String>,
    /// Bounds as Python literals, in the unit.
    pub minimum: Option<String>,
    pub maximum: Option<String>,
    pub decimals: Option<u32>,
    pub length: Option<i64>,
    /// A list of at most this many values.
    pub capacity: Option<i64>,
    pub choices: Vec<String>,
    pub description: String,
}

/// A name as Python writes it: snake case, escaped if it is a reserved word
/// of `model/targets/python.tuml` (`lambda_`).
pub fn py_name(name: &str) -> String {
    targets::escape(
        targets::python(),
        qed_model::naming::snake(name).trim_matches('_'),
    )
}

/// A name in words (`rectangleArea` is `rectangle area`).
fn words(name: &str) -> String {
    qed_model::naming::snake(name)
        .trim_matches('_')
        .replace('_', " ")
}

fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or(String::new(), |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}

/// `>` lines are wrapped prose: one line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a word is a Python identifier made of the characters qed writes.
fn is_identifier(word: &str) -> bool {
    let mut c = word.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

/// Whether a text is a dotted Python module name (`my_tools.wrap`).
fn is_module(text: &str) -> bool {
    text.split('.').all(is_identifier)
}

impl Server {
    fn new(model: &Model, settings: &Mcp) -> Result<Server, CartridgeError> {
        for (what, module) in std::iter::once(("library", &settings.library))
            .chain(settings.wrapper.iter().map(|w| ("wrapper", w)))
        {
            if !is_module(module) {
                return Err(unsupported(
                    &model.name,
                    format!("the {what} `{module}` is not a Python module name"),
                ));
            }
        }
        let options = settings
            .options
            .iter()
            .map(|o| {
                if !is_identifier(&o.name) || targets::is_reserved(targets::python(), &o.name) {
                    return Err(unsupported(
                        &model.name,
                        format!("the option `{}` is not a Python name", o.name),
                    ));
                }
                if !o.values.contains(&o.default) {
                    return Err(unsupported(
                        &model.name,
                        format!(
                            "the default of the option `{}` is not among its values",
                            o.name
                        ),
                    ));
                }
                Ok(Option_ {
                    name: o.name.clone(),
                    description: o.description.clone(),
                    values: o.values.clone(),
                    default: o.default.clone(),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !options.is_empty() && settings.wrapper.is_none() {
            return Err(unsupported(
                &model.name,
                "options are given to the wrapper: name a `wrapper` module in `[mcp]`",
            ));
        }
        let mut tools = Vec::new();
        for op in model
            .operations
            .iter()
            .filter(|o| o.cases.is_empty() && o.context.is_none())
        {
            tools.push(tool(model, op, settings, &options)?);
        }
        if tools.is_empty() {
            return Err(unsupported(
                &model.name,
                "the model has no operation to serve: a tool is an operation of a library (`Operation NAME with … gives ….`)",
            ));
        }
        let names: BTreeSet<&str> = tools.iter().map(|t| t.name.as_str()).collect();
        if names.len() != tools.len() {
            return Err(unsupported(
                &model.name,
                "two operations have the same name in snake case",
            ));
        }
        if let Some(unknown) = settings.tools.keys().find(|k| !names.contains(k.as_str())) {
            return Err(unsupported(
                &model.name,
                format!(
                    "the profile binds the tool `{unknown}`, which the model does not have; tools: {}",
                    names.into_iter().collect::<Vec<_>>().join(", ")
                ),
            ));
        }
        let package = format!("{}_mcp", py_name(&model.name).trim_end_matches('_'));
        Ok(Server {
            model: model.name.clone(),
            version: model.version,
            name: settings
                .server
                .clone()
                .unwrap_or_else(|| model.name.clone()),
            instructions: model
                .description
                .as_deref()
                .map(one_line)
                .unwrap_or_default(),
            package,
            library: settings.library.clone(),
            wrapper: settings.wrapper.clone(),
            options,
            tools,
        })
    }
}

/// The tool of a bridge.
fn tool(
    model: &Model,
    op: &Operation,
    settings: &Mcp,
    options: &[Option_],
) -> Result<Tool, CartridgeError> {
    let name = py_name(&op.name);
    let Some(description) = op.description.as_deref().map(one_line) else {
        return Err(unsupported(
            &op.id,
            "a tool needs a description: add a `>` line under the operation",
        ));
    };
    let binding = settings.tools.get(&name);
    let mut params = Vec::new();
    for p in &op.params {
        let mut v = value(model, op, p)?;
        if let Some(k) = binding.and_then(|b| b.arguments.get(&v.name)) {
            if !is_identifier(k) {
                return Err(unsupported(
                    &op.id,
                    format!("the keyword `{k}` of `{}` is not a Python name", v.name),
                ));
            }
            v.keyword = k.clone();
        }
        if options.iter().any(|o| o.name == v.name) {
            return Err(unsupported(
                &op.id,
                format!(
                    "the parameter `{}` has the name of an option of the profile",
                    v.name
                ),
            ));
        }
        params.push(v);
    }
    if let Some(b) = binding
        && let Some(k) = b
            .arguments
            .keys()
            .find(|k| !params.iter().any(|p| &p.name == *k))
    {
        return Err(unsupported(
            &op.id,
            format!("the profile renames `{k}`, which is not a parameter of the tool"),
        ));
    }
    let function = match binding.and_then(|b| b.function.clone()) {
        Some(f) if !is_identifier(&f) => {
            return Err(unsupported(
                &op.id,
                format!("the function `{f}` is not a Python name"),
            ));
        }
        Some(f) => f,
        None => name.clone(),
    };
    let mut result = value(model, op, &op.result)?;
    result.name = "result".into();
    Ok(Tool {
        title: capitalised(&words(&op.name)),
        name,
        description,
        operation: op.name.clone(),
        function,
        params,
        result,
        refuses: op.refuses,
        effect: binding.map(|b| b.effect).unwrap_or_default(),
        open_world: binding.is_some_and(|b| b.open_world),
    })
}

/// The contract of a parameter: refused when JSON cannot carry it with its
/// bounds.
fn value(model: &Model, op: &Operation, p: &Parameter) -> Result<Value, CartridgeError> {
    let what = if p.name == "result" {
        "the result".to_string()
    } else {
        format!("the parameter `{}`", p.name)
    };
    let refuse = |reason: &str| unsupported(&op.id, format!("{what}: {reason}"));
    let decimals = p.decimals.map(|d| d as u32);
    // Lowered models name the resolution (`metres with 2 decimals`).
    let unit = p.unit.as_ref().map(|u| match decimals {
        Some(d) => u
            .name
            .trim_end_matches(&format!(" with {d} decimals"))
            .to_string(),
        None => u.name.clone(),
    });
    let bound = |n: i64| match decimals {
        Some(d) => qed_model::decimals::text(n, d),
        None => n.to_string(),
    };
    let (kind, minimum, maximum, choices) = match &p.r#type {
        TypeRef::PrimTypeRef { prim } => match prim {
            PrimType::Int | PrimType::Decimal => {
                let Some(r) = &p.range else {
                    return Err(refuse(
                        "a number a tool takes or gives needs a range (`from … to …`); write a decimal as a measure with decimals",
                    ));
                };
                let kind = if decimals.is_some() || *prim == PrimType::Decimal {
                    Kind::Number
                } else {
                    Kind::Integer
                };
                (kind, Some(bound(r.min)), Some(bound(r.max)), Vec::new())
            }
            PrimType::Bool => (Kind::Boolean, None, None, Vec::new()),
            PrimType::String => {
                if p.length.is_none() {
                    return Err(refuse("a text a tool takes or gives needs a length"));
                }
                (Kind::Text, None, None, Vec::new())
            }
            PrimType::Id => return Err(refuse("identifiers are not served by tools yet")),
        },
        TypeRef::EnumTypeRef { target } => {
            let Some(e) = model.enums.iter().find(|e| &e.id == target) else {
                return Err(refuse("its enumeration is not in the model"));
            };
            let choices = e.literals.iter().map(|l| l.name.clone()).collect();
            (Kind::Choice, None, None, choices)
        }
        TypeRef::ClassTypeRef { .. } => {
            return Err(refuse("objects are not served by tools yet"));
        }
    };
    let name = py_name(&p.name);
    let mut v = Value {
        keyword: name.clone(),
        name,
        kind,
        unit,
        minimum,
        maximum,
        decimals,
        length: p.length,
        capacity: p.capacity,
        choices,
        description: String::new(),
    };
    let enum_text = match &p.r#type {
        TypeRef::EnumTypeRef { target } => model
            .enums
            .iter()
            .find(|e| &e.id == target)
            .and_then(|e| e.description.as_deref())
            .map(one_line),
        _ => None,
    };
    v.description = describe(&words(&p.name), &v, enum_text.as_deref());
    Ok(v)
}

/// A one-line description of a value from its contract, its unit last:
/// `Width: from 0.1 to 100, with at most 2 decimals, in metres.`
fn describe(words: &str, v: &Value, enum_text: Option<&str>) -> String {
    let mut each = Vec::new();
    if let (Some(lo), Some(hi)) = (&v.minimum, &v.maximum) {
        each.push(format!("from {lo} to {hi}"));
    }
    if let Some(d) = v.decimals {
        each.push(format!("with at most {d} decimals"));
    }
    if let Some(n) = v.length {
        each.push(format!("at most {n} characters"));
    }
    if !v.choices.is_empty() {
        each.push(format!("one of {}", v.choices.join(", ")));
    }
    if let Some(u) = &v.unit {
        each.push(format!("in {u}"));
    }
    let mut body = each.join(", ");
    if let Some(c) = v.capacity {
        body = if body.is_empty() {
            format!("a list of at most {c} values")
        } else {
            format!("a list of at most {c} values, each {body}")
        };
    }
    if let Some(t) = enum_text {
        let mut c = t.trim_end_matches('.').chars();
        let t = c.next().map_or(String::new(), |f| {
            f.to_lowercase().collect::<String>() + c.as_str()
        });
        body = if body.is_empty() {
            t
        } else {
            format!("{t}; {body}")
        };
    }
    if body.is_empty() {
        format!("{}.", capitalised(words))
    } else {
        format!("{}: {body}.", capitalised(words))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(py_name("rectangleArea"), "rectangle_area");
        assert_eq!(py_name("lambda"), "lambda_");
        assert_eq!(words("meanLoad"), "mean load");
        assert!(is_module("tools.wrap") && !is_module("tools..wrap") && !is_module("1x"));
    }
}
