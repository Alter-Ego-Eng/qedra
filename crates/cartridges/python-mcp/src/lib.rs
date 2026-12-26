//! The `python-mcp` cartridge: a Python server of the Model Context Protocol
//! (the official `mcp` SDK) that serves the model's operations as tools.
//!
//! Each bridge of the model (an operation known by its contract, implemented
//! by a library outside the model) becomes one tool:
//!
//! - its name is the operation's in snake case, its description the
//!   operation's `>` lines (required);
//! - each parameter is typed from the model, with its range (`minimum`,
//!   `maximum`), its unit, its lengths, its format (a pattern the whole
//!   text matches) or the sizes of its list in the input schema, and a
//!   one-line description built from them;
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
//! destructive), whether it reaches outside the server, the library's own
//! names of the function and its keywords, and whether its result may be
//! absent. A deployment's facts are profile settings too: a context factory
//! called once per tool call (the caller's workspace), passed to the library
//! and shown to the wrapper; named tool sets; and which tools a gateway
//! forwards to a worker (`routing.py`, data without the SDK).
//!
//! A parameter or a result may be an object of a class (`- settings:
//! Settings` in it holds one contained object): a pydantic model in
//! `models.py`, checked field by field; an object of one of several kinds is
//! a discriminated union on `kind` ([`objects`]).
//!
//! Library operations with a body and operations of a class are not tools:
//! they are part of the model's behaviour, not of a library.

mod objects;
mod python;

use std::collections::BTreeSet;

use qed_cartridge_api::bounded::unsupported;
use qed_cartridge_api::python_layout as layout;
use qed_cartridge_api::targets;
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_mda::profile::{Mcp, McpEffect};
use qed_model::ir::{Model, Operation, Parameter, PrimType, Sensitivity, TypeRef};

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
    /// Errors never repeat the arguments of a call, and objects are printed
    /// without their marked values. The server writes no log of its own; what
    /// the library writes or raises is the library's.
    fn protects(&self) -> &'static [Sensitivity] {
        &[Sensitivity::Personal]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let model = input.model;
        qed_cartridge_api::procedure::refuse_rights(
            model,
            "an MCP server has no caller identity to check (docs/research/roles.md)",
        )?;
        let Some(settings) = input.settings.and_then(|p| p.mcp.as_ref()) else {
            return Err(unsupported(
                &model.name,
                "the MCP server needs an `[mcp]` section in the profile, naming at least the Python `library` that implements the operations",
            ));
        };
        let width = settings.line_length.unwrap_or(layout::WIDTH);
        // The fixed parts are written in lines of at most 88 columns.
        if !(layout::WIDTH..=320).contains(&width) {
            return Err(unsupported(
                &model.name,
                format!(
                    "the line length {width} is not from 88 (the fixed parts' lines) to 320 (ruff's limit)"
                ),
            ));
        }
        let server = Server::new(model, settings)?;
        layout::with_width(width, || files(&server, out))
    }
}

/// The package's files.
fn files(server: &Server, out: &mut Emitter) -> Result<(), CartridgeError> {
    let package = server.package.clone();
    out.emit("pyproject.toml", python::pyproject(server))?;
    out.emit(".gitignore", "__pycache__/\n*.egg-info/\n")?;
    out.emit(format!("{package}/__init__.py"), python::init(server))?;
    out.emit(format!("{package}/__main__.py"), python::main_module())?;
    out.emit(format!("{package}/contract.py"), python::contract())?;
    if !server.objects.is_empty() {
        out.emit(format!("{package}/models.py"), objects::models(server))?;
    }
    out.emit(format!("{package}/tools.py"), python::tools(server))?;
    out.emit(format!("{package}/routing.py"), python::routing(server))?;
    out.emit(format!("{package}/server.py"), python::server(server))?;
    Ok(())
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
    pub context: Option<Context>,
    /// Named tool sets, by name, each with its tools in the profile's order.
    pub sets: Vec<(String, Vec<String>)>,
    pub tools: Vec<Tool>,
    /// The classes of the objects the tools take and give, a class after
    /// those it holds.
    pub objects: Vec<objects::Object>,
    /// The unions of kinds among them: the class and its kinds' names.
    pub unions: Vec<(String, Vec<String>)>,
}

/// The per-request context: `from module import function`, given to the
/// library as `keyword`.
pub(crate) struct Context {
    pub module: String,
    pub function: String,
    pub keyword: String,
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
    /// Forwarded by a gateway to a worker, rather than run in the gateway.
    pub worker: bool,
}

/// What a value is, as JSON gives it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Integer,
    Number,
    Boolean,
    Text,
    Choice,
    /// An instant in UTC: a `datetime` (ISO 8601 with a `Z` on the wire).
    Moment,
    /// A day of the calendar: a `date` (`2026-12-24`).
    Date,
    /// An object of a class: a pydantic model, a JSON object.
    Object,
    /// An object of one of several kinds: a JSON object naming its kind
    /// under `kind`.
    Union,
}

/// The contract of a parameter or of a result.
pub(crate) struct Value {
    /// The public name.
    pub name: String,
    /// The library's keyword.
    pub keyword: String,
    pub kind: Kind,
    pub unit: Option<String>,
    /// Bounds as Python literals, in the unit; a decimal's may be
    /// excluded (`greater than 0`).
    pub minimum: Option<String>,
    pub maximum: Option<String>,
    pub minimum_excluded: bool,
    pub maximum_excluded: bool,
    pub decimals: Option<u32>,
    pub length: Option<i64>,
    /// The fewest characters of a text.
    pub min_length: Option<i64>,
    /// The format of a text: its name, and its pattern as a regular
    /// expression the whole text matches.
    pub format: Option<(String, String)>,
    /// A list of at most this many values.
    pub capacity: Option<i64>,
    /// A list of at least this many values.
    pub fewest: Option<i64>,
    pub choices: Vec<String>,
    pub description: String,
    /// A result that may be absent (`None`, "not found"); a field of an
    /// object that may be absent.
    pub optional: bool,
    /// The Python type of an object (`Settings`, `Elevation`).
    pub object: Option<String>,
    /// The constants of the contracts of its kinds (`SETTINGS`).
    pub parts: Vec<String>,
    /// Personal data: no error and no printed object repeats it.
    pub marked: bool,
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
    /// Whether a tool takes or gives personal data, itself or in an object.
    pub fn marked(&self) -> bool {
        let tools = self.tools.iter();
        let values = tools.flat_map(|t| t.params.iter().chain([&t.result]));
        let fields = self.objects.iter().flat_map(|o| &o.fields);
        values.chain(fields).any(|v| v.marked)
    }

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
        let context = settings
            .context
            .as_deref()
            .map(|c| context(&model.name, c, settings.context_keyword.as_deref()))
            .transpose()?;
        if context.is_none() && settings.context_keyword.is_some() {
            return Err(unsupported(
                &model.name,
                "`context_keyword` names the library's keyword for the context: name the factory too (`context = \"module:function\"`)",
            ));
        }
        let mut tools = Vec::new();
        for op in model
            .operations
            .iter()
            .filter(|o| o.cases.is_empty() && o.context.is_none())
        {
            tools.push(tool(model, op, settings, &options, context.as_ref())?);
        }
        if tools.is_empty() {
            return Err(unsupported(
                &model.name,
                "the model has no operation to serve: a tool is an operation of a library (`Operation NAME with … gives ….`)",
            ));
        }
        let names: BTreeSet<String> = tools.iter().map(|t| t.name.clone()).collect();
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
                    names
                        .iter()
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            ));
        }
        let known = |what: &str, name: &str| {
            if names.contains(name) {
                Ok(())
            } else {
                Err(unsupported(
                    &model.name,
                    format!(
                        "{what} names the tool `{name}`, which the model does not have; tools: {}",
                        names
                            .iter()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                ))
            }
        };
        let mut sets = Vec::new();
        for (set, members) in &settings.sets {
            if !is_identifier(set) {
                return Err(unsupported(
                    &model.name,
                    format!("the tool set `{set}` is not a Python name"),
                ));
            }
            if members.is_empty() {
                return Err(unsupported(
                    &model.name,
                    format!("the tool set `{set}` has no tools"),
                ));
            }
            let mut seen = BTreeSet::new();
            for m in members {
                known(&format!("the tool set `{set}`"), m)?;
                if !seen.insert(m.as_str()) {
                    return Err(unsupported(
                        &model.name,
                        format!("the tool set `{set}` names `{m}` twice"),
                    ));
                }
            }
            sets.push((set.clone(), members.clone()));
        }
        let mut seen = BTreeSet::new();
        for w in &settings.worker_tools {
            known("`worker_tools`", w)?;
            if !seen.insert(w.as_str()) {
                return Err(unsupported(
                    &model.name,
                    format!("`worker_tools` names `{w}` twice"),
                ));
            }
        }
        for t in &mut tools {
            t.worker = seen.contains(t.name.as_str());
        }
        let package = format!("{}_mcp", py_name(&model.name).trim_end_matches('_'));
        let (objects, unions) = objects::objects(model, &tools)?;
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
            context,
            sets,
            tools,
            objects,
            unions,
        })
    }
}

/// The tool of a bridge.
fn tool(
    model: &Model,
    op: &Operation,
    settings: &Mcp,
    options: &[Option_],
    context: Option<&Context>,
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
        let mut v = value(model, &op.id, p)?;
        if let Some(k) = binding.and_then(|b| b.arguments.get(&v.name)) {
            if !is_identifier(k) {
                return Err(unsupported(
                    &op.id,
                    format!("the keyword `{k}` of `{}` is not a Python name", v.name),
                ));
            }
            v.keyword = k.clone();
        }
        if let Some(c) = context.filter(|c| c.keyword == v.keyword) {
            return Err(unsupported(
                &op.id,
                format!(
                    "the parameter `{}` is given to the library as `{}`, the keyword of the context: rename one (`context_keyword`, or `arguments` of the tool)",
                    v.name, c.keyword
                ),
            ));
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
    let mut result = value(model, &op.id, &op.result)?;
    result.name = "result".into();
    result.optional = binding.is_some_and(|b| b.optional_result);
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
        worker: false,
    })
}

/// The context factory `module:function`, and the library's keyword for
/// what it gives.
fn context(model: &str, text: &str, keyword: Option<&str>) -> Result<Context, CartridgeError> {
    let Some((module, function)) = text
        .split_once(':')
        .filter(|(m, f)| is_module(m) && is_identifier(f))
    else {
        return Err(unsupported(
            model,
            format!(
                "the context `{text}` is not a factory `module:function` (for example `my_app.workspace:current`)"
            ),
        ));
    };
    let keyword = keyword.unwrap_or("context");
    if !is_identifier(keyword) || targets::is_reserved(targets::python(), keyword) {
        return Err(unsupported(
            model,
            format!("the context keyword `{keyword}` is not a Python name"),
        ));
    }
    Ok(Context {
        module: module.to_string(),
        function: function.to_string(),
        keyword: keyword.to_string(),
    })
}

/// The contract of a parameter: refused when JSON cannot carry it with its
/// bounds.
pub(crate) fn value(model: &Model, owner: &str, p: &Parameter) -> Result<Value, CartridgeError> {
    let what = if p.name == "result" {
        "the result".to_string()
    } else {
        format!("the parameter `{}`", p.name)
    };
    let refuse = |reason: &str| unsupported(owner, format!("{what}: {reason}"));
    let decimals = p.decimals.map(|d| d as u32);
    // Lowered models name the resolution (`metres with 2 decimals`).
    let unit = p.unit.as_ref().map(|u| match decimals {
        Some(d) => u
            .name
            .trim_end_matches(&format!(" with {d} decimals"))
            .to_string(),
        None => u.name.clone(),
    });
    let bound = |n: i64| match &p.range {
        Some(r) => r.number(n, p.decimals),
        None => n.to_string(),
    };
    let (kind, minimum, maximum, choices) = match &p.r#type {
        TypeRef::PrimTypeRef { prim } => match prim {
            PrimType::Int | PrimType::Decimal => {
                let Some(r) = &p.range else {
                    return Err(refuse(
                        "a number a tool takes or gives needs a range (`from … to …`, or for a decimal `greater than … and at most …` or `at least …`)",
                    ));
                };
                let kind = if decimals.is_some() || *prim == PrimType::Decimal {
                    Kind::Number
                } else {
                    Kind::Integer
                };
                // A decimal's range may have one bound only (`at least 0`).
                (
                    kind,
                    r.has_min().then(|| bound(r.min)),
                    r.has_max().then(|| bound(r.max)),
                    Vec::new(),
                )
            }
            PrimType::Bool => (Kind::Boolean, None, None, Vec::new()),
            PrimType::String => {
                if p.length.is_none() {
                    return Err(refuse("a text a tool takes or gives needs a length"));
                }
                (Kind::Text, None, None, Vec::new())
            }
            PrimType::Id => return Err(refuse("identifiers are not served by tools yet")),
            PrimType::Moment => (Kind::Moment, None, None, Vec::new()),
            PrimType::Date => (Kind::Date, None, None, Vec::new()),
        },
        TypeRef::EnumTypeRef { target } => {
            let Some(e) = model.enums.iter().find(|e| &e.id == target) else {
                return Err(refuse("its enumeration is not in the model"));
            };
            let choices = e.literals.iter().map(|l| l.name.clone()).collect();
            (Kind::Choice, None, None, choices)
        }
        TypeRef::ClassTypeRef { target } => {
            if qed_cartridge_api::contained::union(model, target) {
                (Kind::Union, None, None, Vec::new())
            } else {
                (Kind::Object, None, None, Vec::new())
            }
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
        minimum_excluded: p.range.as_ref().is_some_and(|r| r.min_excluded),
        maximum_excluded: p.range.as_ref().is_some_and(|r| r.max_excluded),
        decimals,
        length: p.length,
        min_length: p.minimum_length,
        format: match &p.format {
            Some(id) => {
                let Some(f) = qed_cartridge_api::pattern::find(model, id) else {
                    return Err(refuse("its text format is not in the model"));
                };
                Some((
                    f.kind.name.clone(),
                    qed_cartridge_api::pattern::regex(f.pattern),
                ))
            }
            None => None,
        },
        capacity: p.capacity,
        fewest: p.fewest,
        choices,
        description: String::new(),
        optional: false,
        object: None,
        parts: Vec::new(),
        marked: p.sensitivity.is_some(),
    };
    if let TypeRef::ClassTypeRef { target } = &p.r#type {
        let class = qed_cartridge_api::contained::class(model, target)
            .ok_or_else(|| refuse("its class is not in the model"))?;
        v.object = Some(class.name.clone());
        v.parts = qed_cartridge_api::contained::concrete(model, target)
            .iter()
            .map(|k| objects::constant(&k.name))
            .collect();
    }
    let enum_text = match &p.r#type {
        TypeRef::EnumTypeRef { target } => model
            .enums
            .iter()
            .find(|e| &e.id == target)
            .and_then(|e| e.description.as_deref())
            .map(one_line),
        TypeRef::ClassTypeRef { target } => qed_cartridge_api::contained::class(model, target)
            .and_then(|c| c.description.as_deref())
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
    let low = |lo: &str| match v.minimum_excluded {
        true => format!("greater than {lo}"),
        false => format!("at least {lo}"),
    };
    let high = |hi: &str| match v.maximum_excluded {
        true => format!("less than {hi}"),
        false => format!("at most {hi}"),
    };
    match (&v.minimum, &v.maximum) {
        (Some(lo), Some(hi)) if !v.minimum_excluded && !v.maximum_excluded => {
            each.push(format!("from {lo} to {hi}"));
        }
        (Some(lo), Some(hi)) => each.push(format!("{} and {}", low(lo), high(hi))),
        // A decimal with one bound (`at least 0`).
        (Some(lo), None) if v.kind == Kind::Number => each.push(low(lo)),
        (None, Some(hi)) if v.kind == Kind::Number => each.push(high(hi)),
        _ => {}
    }
    if let Some(d) = v.decimals {
        each.push(format!("with at most {d} decimals"));
    }
    match (v.min_length, v.length) {
        (Some(k), Some(n)) if k == n => each.push(format!("exactly {n} characters")),
        (Some(k), Some(n)) => each.push(format!("at least {k} and at most {n} characters")),
        (Some(k), None) => each.push(format!("at least {k} characters")),
        (None, Some(n)) => each.push(format!("at most {n} characters")),
        (None, None) => {}
    }
    if let Some((name, _)) = &v.format {
        each.push(format!("written as {name}"));
    }
    if !v.choices.is_empty() {
        each.push(format!("one of {}", v.choices.join(", ")));
    }
    if let Some(u) = &v.unit {
        each.push(format!("in {u}"));
    }
    match v.kind {
        Kind::Moment => each.push("a moment in UTC, as 2026-12-24T09:30:00Z".into()),
        Kind::Date => each.push("a date, as 2026-12-24".into()),
        _ => {}
    }
    if v.marked {
        each.push("personal data".into());
    }
    let mut body = each.join(", ");
    if let Some(c) = v.capacity {
        let size = match v.fewest {
            Some(k) if k == c => format!("exactly {c}"),
            Some(k) => format!("at least {k} and at most {c}"),
            None => format!("at most {c}"),
        };
        body = if body.is_empty() {
            format!("a list of {size} values")
        } else {
            format!("a list of {size} values, each {body}")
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
