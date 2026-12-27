//! The `typescript-types` cartridge: the types of a model's data as a typed
//! TypeScript package, for the compiler before the program runs and with a
//! schema of each while it does (docs/guide/types.md). The same cartridge
//! writes the types of a user's model and those of qed's own metamodels
//! (profile `self`): the profile's `[types]` says how, never the cartridge.
//!
//! Two transformations written in qed do the work:
//! `model/transformations/data-types.tuml` says what the types of a model
//! are, whatever the language, and
//! `model/transformations/typescript-types.tuml` writes them in TypeScript
//! (`model/self/typescript.tuml`), printed by
//! `model/grammar/typescript.print.ebnf`. This crate adds what is the same
//! for every model: `values.ts` (personal data, exact decimals, schemas,
//! checks) and `codec.ts` (JSON), kept in `templates/`.

use std::sync::LazyLock;

use qed_cartridge_api::data_types::{self, DataTypes};
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input, targets};
use qed_mda::profile::Json;
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammar::typescript::doc;
use qed_model::grammar::unparse;
use qed_model::grammars::PrintingGrammar;
use qed_model::ir::{Model, Sensitivity};
use qed_model::transformation::Transformation;
use qed_model::{metamodels, naming, tuml};
use serde_json::Value;

pub struct TypeScriptTypes;

const VALUES: &str = include_str!("../templates/values.ts");
const CODEC: &str = include_str!("../templates/codec.ts");
const TSCONFIG: &str = include_str!("../templates/tsconfig.json");

impl Cartridge for TypeScriptTypes {
    fn id(&self) -> &'static str {
        "typescript-types"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["types", "self"]
    }
    /// Personal data has a type that is no text and does not print. A
    /// secret is refused: it is never given back, and an object made of
    /// values gives back each of them.
    fn protects(&self) -> &'static [Sensitivity] {
        &[Sensitivity::Personal]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let Some(data) = data_types::made(input)? else {
            return Ok(());
        };
        let package = format!("{}-types", naming::kebab(&data.model.name));
        // qed's own types are folders beside its Rust and Lean, in
        // `generated/self`, for a package that holds several.
        let own = input.profile == "self";
        let root = match own {
            true => format!("typescript/{package}"),
            false => "src".to_string(),
        };
        if !own {
            out.emit("package.json", manifest(&data.model, &package))?;
            out.emit("tsconfig.json", TSCONFIG)?;
            out.emit(".gitignore", "node_modules/\ndist/\n")?;
        }
        out.emit(format!("{root}/index.ts"), index(&data))?;
        modules(&data, &root, out)
    }
}

/// The types and what they are written with, in the directory `root`:
/// `values.ts`, `codec.ts` and `model.ts`, for a package that has them inside
/// (`web-app`).
pub fn modules(data: &DataTypes, root: &str, out: &mut Emitter) -> Result<(), CartridgeError> {
    let checks = data.settings.checks.to_string();
    out.emit(
        format!("{root}/values.ts"),
        VALUES.replace("@CHECKS@", &checks),
    )?;
    out.emit(format!("{root}/codec.ts"), codec(data.settings.json))?;
    out.emit(format!("{root}/model.ts"), printed(&made(data)?)?)
}

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("typescript-types: {e}"))
}

fn transformation(name: &str, text: &str) -> Transformation {
    tuml::transformation::parse(text)
        .unwrap_or_else(|e| panic!("model/transformations/{name}.tuml: {e}"))
}

/// The module of the types, as an instance of `model/self/typescript.tuml`:
/// its items, then the names they ask of `values.ts`.
fn made(data: &DataTypes) -> Result<Value, CartridgeError> {
    static TYPESCRIPT: LazyLock<Transformation> = LazyLock::new(|| {
        transformation(
            "typescript-types",
            include_str!("../../../../model/transformations/typescript-types.tuml"),
        )
    });
    static IMPORTS: LazyLock<Transformation> = LazyLock::new(|| {
        transformation(
            "typescript-imports",
            include_str!("../../../../model/transformations/typescript-imports.tuml"),
        )
    });
    let module = qed_transform::run(
        &TYPESCRIPT,
        &[
            metamodels::data_types(),
            metamodels::qed(),
            metamodels::profile(),
            metamodels::target(),
        ],
        metamodels::typescript(),
        &[
            data.types.clone(),
            data.source.clone(),
            data.profile.clone(),
            serde_json::to_value(targets::typescript()).map_err(fail)?,
        ],
    )
    .map_err(CartridgeError::Transformation)?;
    qed_transform::run(
        &IMPORTS,
        &[metamodels::typescript()],
        metamodels::typescript(),
        &[module],
    )
    .map_err(CartridgeError::Transformation)
}

/// A module of `model/self/typescript.tuml`, laid out as prettier does.
pub fn printed(module: &Value) -> Result<String, CartridgeError> {
    static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
        parse_ebnf(
            "typescript.print",
            include_str!("../../../../model/grammar/typescript.print.ebnf"),
        )
        .unwrap_or_else(|e| panic!("model/grammar/typescript.print.ebnf: {e}"))
    });
    unparse::print(&GRAMMAR, "module", module).map_err(fail)
}

fn codec(json: Json) -> String {
    let (shape, canonical) = match json {
        Json::Tagged => (
            " * The shape is that of qed's services: names in snake case, the kind of an\n \
             * object of one of several kinds under `kind`, a decimal as a text, a moment as\n \
             * `2026-12-24T09:30:00Z` and a day as `2026-12-24`.",
            "false",
        ),
        Json::Canonical => (
            " * The shape is that of qed's own data, byte for byte as qed writes it: names as\n \
             * the model has them (`irVersion`), keys sorted, `null` for what is absent, an\n \
             * object of one of several kinds under the name of its kind\n \
             * (`{\"PrimTypeRef\": {...}}`).",
            "true",
        ),
    };
    CODEC
        .replace("@SHAPE@", shape)
        .replace("@CANONICAL@", canonical)
}

/// `index.ts`: every name of the package, from one place.
fn index(data: &DataTypes) -> String {
    let model = &data.model;
    let checked = match data.settings.checks {
        true => "",
        false => " Neither checks a rule of the model.",
    };
    let documentation = doc(
        &format!(
            "The types of the data of the model {} (version {}).\n\n`decode(TYPE, text)` reads an object from JSON and `encode(TYPE, object)` writes it.{checked}\n\nGenerated by qed (cartridge `typescript-types`) from the model; do not edit.",
            model.name, model.version,
        ),
        0,
    );
    format!(
        "{documentation}\n\n\
         export {{ DecodeError, decode, encode, fromData, toData }} from \"./codec.ts\";\n\
         export * from \"./model.ts\";\n\
         export {{\n  \
           type Branded,\n  type CheckedObject,\n  Day,\n  Decimal,\n  InvalidValueError,\n  \
           type Maker,\n  Moment,\n  type Named,\n  type OneOf,\n  Personal,\n  type Schema,\n\
         }} from \"./values.ts\";\n"
    )
}

fn manifest(model: &Model, package: &str) -> String {
    let text = |s: &str| serde_json::to_string(s).expect("a string is JSON");
    format!(
        "{{\n  \
           \"name\": {name},\n  \
           \"version\": \"{version}.0.0\",\n  \
           \"description\": {description},\n  \
           \"private\": true,\n  \
           \"type\": \"module\",\n  \
           \"sideEffects\": false,\n  \
           \"exports\": {{\n    \
             \".\": {{\n      \
               \"types\": \"./dist/index.d.ts\",\n      \
               \"default\": \"./dist/index.js\"\n    \
             }}\n  \
           }},\n  \
           \"files\": [\n    \"dist\",\n    \"src\"\n  ],\n  \
           \"scripts\": {{\n    \
             \"prepare\": \"tsc\"\n  \
           }},\n  \
           \"devDependencies\": {{\n    \
             \"typescript\": \">=5.8\"\n  \
           }}\n\
         }}\n",
        name = text(package),
        version = model.version,
        description = text(&format!(
            "The types of the model {}; generated by qed (cartridge `typescript-types`), do not edit",
            model.name
        )),
    )
}
