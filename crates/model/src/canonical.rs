//! Canonical IR JSON: keys sorted, absent values written as `null`,
//! two-space indentation, trailing newline. Byte-identical to what Lean's
//! derived `ToJson` produces after sorting, so Rust and Lean agree exactly.

use serde::{Serialize, de::DeserializeOwned};

/// Serialize any IR value to canonical JSON text.
pub fn to_string<T: Serialize>(value: &T) -> serde_json::Result<String> {
    // `serde_json::Value` objects are BTreeMaps (no `preserve_order`), so
    // converting first yields sorted keys at every level.
    let value = serde_json::to_value(value)?;
    let mut text = serde_json::to_string_pretty(&value)?;
    text.push('\n');
    Ok(text)
}

/// Parse IR JSON (canonical or not).
pub fn from_str<T: DeserializeOwned>(text: &str) -> serde_json::Result<T> {
    serde_json::from_str(text)
}

/// Re-format IR JSON text into canonical form, validating it against `T`.
pub fn reformat<T: Serialize + DeserializeOwned>(text: &str) -> serde_json::Result<String> {
    to_string(&from_str::<T>(text)?)
}

/// JSON Schema (draft 2020-12) of the IR exchange format, in canonical form.
pub fn ir_schema() -> serde_json::Result<String> {
    let mut schema = schemars::schema_for!(crate::ir::Model);
    schema.insert("$id".into(), "https://qed.dev/schema/ir/v1.json".into());
    schema.insert("title".into(), "qed IR v1".into());
    to_string(&schema)
}

/// The IR's packages, each with the types it declares (step 32c): the
/// root package first, then the packages it uses.
fn ir_packages() -> [(&'static str, &'static [&'static str]); 5] {
    [
        ("qed", crate::ir::DECLARED),
        ("expressions", crate::expressions::DECLARED),
        ("types", crate::types::DECLARED),
        ("machines", crate::machines::DECLARED),
        ("instances", crate::instances::DECLARED),
    ]
}

/// The JSON Schema of the IR in one file per package (step 32c), as
/// `(path, text)` pairs relative to a reference directory:
/// `ir.v1.schema.json`, a root of a few lines, and `ir/PACKAGE.v1.schema.json`,
/// each holding the definitions of the types its package declares and
/// naming the others by `$ref` across files. [`ir_schema`] is the same
/// schema in one file, for tools that do not follow references.
pub fn ir_schema_files() -> serde_json::Result<Vec<(String, String)>> {
    use serde_json::{Map, Value};
    let bundle = serde_json::to_value(schemars::schema_for!(crate::ir::Model))?;
    let Value::Object(mut root) = bundle else {
        unreachable!("a schema is an object")
    };
    let draft = root.remove("$schema").unwrap_or(Value::Null);
    let mut defs = match root.remove("$defs") {
        Some(Value::Object(d)) => d,
        _ => Map::new(),
    };
    // The root type is a definition of its package like any other.
    defs.insert("Model".into(), Value::Object(root));
    let packages = ir_packages();
    let owner = |name: &str| {
        packages
            .iter()
            .find(|(_, declared)| declared.contains(&name))
            .map_or("qed", |(p, _)| *p)
    };
    fn relink(v: &mut Value, here: &str, owner: &dyn Fn(&str) -> &'static str) {
        match v {
            Value::Object(o) => {
                if let Some(Value::String(r)) = o.get_mut("$ref")
                    && let Some(name) = r.strip_prefix("#/$defs/")
                    && owner(name) != here
                {
                    *r = format!("{}.v1.schema.json#/$defs/{name}", owner(name));
                }
                o.values_mut().for_each(|v| relink(v, here, owner));
            }
            Value::Array(a) => a.iter_mut().for_each(|v| relink(v, here, owner)),
            _ => {}
        }
    }
    let mut files = vec![];
    let mut head = Map::new();
    head.insert("$schema".into(), draft.clone());
    head.insert(
        "$id".into(),
        "https://qed.dev/schema/ir.v1.schema.json".into(),
    );
    head.insert("title".into(), "qed IR v1".into());
    head.insert(
        "description".into(),
        "A qed model: the root of the IR schema, whose packages are in `ir/`.".into(),
    );
    head.insert("$ref".into(), "ir/qed.v1.schema.json#/$defs/Model".into());
    files.push(("ir.v1.schema.json".to_string(), to_string(&head)?));
    for (package, _) in packages {
        let mut own = Map::new();
        for (name, def) in &defs {
            if owner(name) == package {
                let mut def = def.clone();
                relink(&mut def, package, &owner);
                own.insert(name.clone(), def);
            }
        }
        let mut file = Map::new();
        file.insert("$schema".into(), draft.clone());
        file.insert(
            "$id".into(),
            format!("https://qed.dev/schema/ir/{package}.v1.schema.json").into(),
        );
        file.insert(
            "title".into(),
            format!("qed IR v1, package {package}").into(),
        );
        file.insert("$defs".into(), Value::Object(own));
        files.push((format!("ir/{package}.v1.schema.json"), to_string(&file)?));
    }
    Ok(files)
}

/// Every published schema, as `(path, text)` pairs relative to
/// `docs/reference`: the IR in packages, the platform model, target models,
/// bounded views, profiles and the two directions of command cartridges
/// (`qed schema --dir`).
pub fn schema_files() -> serde_json::Result<Vec<(String, String)>> {
    let mut files = ir_schema_files()?;
    files.push(("psm.v1.schema.json".into(), platform_schema()?));
    files.push(("target.v1.schema.json".into(), target_schema()?));
    files.push(("view.v1.schema.json".into(), view_schema()?));
    files.push(("profile.v1.schema.json".into(), profile_schema()?));
    files.push(("answer.v1.schema.json".into(), answer_schema()?));
    files.push(("plan.v1.schema.json".into(), plan_schema()?));
    files.push((
        "command-input.v1.schema.json".into(),
        to_string(&command_input_schema())?,
    ));
    files.push((
        "command-output.v1.schema.json".into(),
        to_string(&command_output_schema())?,
    ));
    Ok(files)
}

/// The format command cartridges read and write (step 49).
pub const COMMAND_FORMAT: &str = "qed.command.v1";

/// What a file's `path` must match in a command's output: relative, `/`
/// between its parts, no empty part, no `.` or `..` part, no backslash.
pub const COMMAND_PATH_PATTERN: &str = r"^(?!\.\.?(/|$))(?!.*/\.\.?(/|$))[^/\\]+(/[^/\\]+)*$";

/// JSON Schema of what qed writes on a command cartridge's standard input
/// (step 50). Within `qed.command.v1` fields are only added, never removed
/// or changed, so a program ignores the fields it does not know.
pub fn command_input_schema() -> serde_json::Value {
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://qed.dev/schema/command-input.v1.schema.json",
        "title": "qed command cartridge input v1",
        "description": "What qed writes on a command cartridge's standard input, in canonical form (sorted keys). Within qed.command.v1 fields are only added: ignore the fields you do not know.",
        "type": "object",
        "required": ["format", "cartridge", "model", "profile"],
        "properties": {
            "format": {"const": COMMAND_FORMAT},
            "cartridge": {
                "type": "string",
                "description": "The name the profile gives the command ([commands.NAME])."
            },
            "model": {
                "$ref": "https://qed.dev/schema/ir.v1.schema.json",
                "description": "The model, lowered, with the classes, enumerations, associations and instances of the models it uses."
            },
            "profile": {
                "$ref": "https://qed.dev/schema/profile/v1.json",
                "description": "The profile as a model; programs as written, `{profile_dir}` not replaced."
            }
        }
    })
}

/// JSON Schema of what a command cartridge writes on its standard output
/// (step 50); `qed command-test` checks a program against it.
pub fn command_output_schema() -> serde_json::Value {
    serde_json::json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://qed.dev/schema/command-output.v1.schema.json",
        "title": "qed command cartridge output v1",
        "description": "What a command cartridge writes on its standard output before it exits with 0. Within qed.command.v1 fields are only added; qed ignores the fields it does not know (command-test warns of them).",
        "type": "object",
        "required": ["format", "files"],
        "properties": {
            "format": {"const": COMMAND_FORMAT},
            "files": {
                "type": "array",
                "description": "The files to write, each once, under the cartridge's output directory.",
                "items": {"$ref": "#/$defs/File"}
            },
            "refusals": {
                "type": "array",
                "description": "What the program cannot generate; any refusal fails the generation and nothing is written.",
                "items": {"$ref": "#/$defs/Refusal"}
            }
        },
        "$defs": {
            "File": {
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": {
                        "type": "string",
                        "pattern": COMMAND_PATH_PATTERN,
                        "description": "A relative path inside the output: parts separated by /, none empty, . or .., no backslash."
                    },
                    "text": {"type": "string", "description": "The contents as text (UTF-8)."},
                    "base64": {"type": "string", "description": "The contents as bytes, in standard base64 with padding (RFC 4648)."}
                },
                "oneOf": [
                    {"required": ["text"], "not": {"required": ["base64"]}},
                    {"required": ["base64"], "not": {"required": ["text"]}}
                ]
            },
            "Refusal": {
                "type": "object",
                "required": ["element", "reason"],
                "properties": {
                    "element": {
                        "type": "string",
                        "description": "The model element refused: its name or its id in the input model."
                    },
                    "reason": {"type": "string", "description": "Why, in words a model author can act on."}
                }
            }
        }
    })
}

/// JSON Schema (draft 2020-12) of the platform-specific model, in canonical form.
pub fn platform_schema() -> serde_json::Result<String> {
    let mut schema = schemars::schema_for!(crate::psm::Platform);
    schema.insert("$id".into(), "https://qed.dev/schema/psm/v1.json".into());
    schema.insert("title".into(), "qed platform-specific model v1".into());
    to_string(&schema)
}

/// JSON Schema of bounded views (`qed view`).
pub fn view_schema() -> serde_json::Result<String> {
    let mut schema = schemars::schema_for!(crate::bounded::View);
    schema.insert("$id".into(), "https://qed.dev/schema/view/v1.json".into());
    schema.insert("title".into(), "qed bounded view v1".into());
    to_string(&schema)
}

/// JSON Schema of target profiles as models (`qed profile NAME`).
pub fn profile_schema() -> serde_json::Result<String> {
    let mut schema = schemars::schema_for!(crate::profile::Profile);
    schema.insert(
        "$id".into(),
        "https://qed.dev/schema/profile/v1.json".into(),
    );
    schema.insert("title".into(), "qed target profile v1".into());
    to_string(&schema)
}

/// JSON Schema of answers to questions (`answer` in the result of `qed ask
/// --format json`).
pub fn answer_schema() -> serde_json::Result<String> {
    let mut schema = schemars::schema_for!(crate::answers::Answer);
    schema.insert("$id".into(), "https://qed.dev/schema/answer/v1.json".into());
    schema.insert("title".into(), "qed answer v1".into());
    to_string(&schema)
}

/// JSON Schema of plans (`qed plan --out`, and `plan` in its JSON).
pub fn plan_schema() -> serde_json::Result<String> {
    let mut schema = schemars::schema_for!(crate::plan::Plan);
    schema.insert("$id".into(), "https://qed.dev/schema/plan/v1.json".into());
    schema.insert("title".into(), "qed plan v1".into());
    to_string(&schema)
}

/// JSON Schema of target models (`*.target.json`).
pub fn target_schema() -> serde_json::Result<String> {
    let mut schema = schemars::schema_for!(crate::target::Target);
    schema.insert("$id".into(), "https://qed.dev/schema/target/v1.json".into());
    schema.insert("title".into(), "qed target model v1".into());
    to_string(&schema)
}
