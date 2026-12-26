//! The `python-types` cartridge: the types of a model's data as a typed
//! Python package, for a type checker before the program runs and for
//! validators while it does (docs/guide/types.md). The same cartridge writes
//! the types of a user's model and those of qed's own metamodels (profile
//! `self`): the profile's `[types]` says how, never the cartridge.
//!
//! Two transformations written in qed do the work:
//! `model/transformations/data-types.tuml` says what the types of a model
//! are, whatever the language, and `model/transformations/python-types.tuml`
//! writes them in Python (`model/self/python.tuml`), printed by
//! `model/grammar/python.print.ebnf`. This crate gives them their inputs,
//! and adds what is the same for every model: `values.py` (personal data,
//! formats, checks) and `codec.py` (JSON), kept in `templates/`.

use std::sync::LazyLock;

use qed_cartridge_api::python_layout::{import_from, list, lit, statement};
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input, pattern, targets};
use qed_mda::profile::{Json, Types};
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammar::unparse;
use qed_model::grammars::PrintingGrammar;
use qed_model::ir::{Model, Pattern, Sensitivity, Unit};
use qed_model::transformation::Transformation;
use qed_model::{metamodels, naming, tuml};
use serde_json::Value;

pub struct PythonTypes;

const VALUES: &str = include_str!("../templates/values.py");
const CODEC: &str = include_str!("../templates/codec.py");

impl Cartridge for PythonTypes {
    fn id(&self) -> &'static str {
        "python-types"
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
        let settings = input.settings.and_then(|p| p.types.clone());
        let types = settings.unwrap_or_default();
        if !types.models.is_empty() && !types.models.contains(&input.model.name) {
            return Ok(());
        }
        // The packages of a metamodel are one package of types.
        let whole = tuml::workspace::compose(input.model, input.used);
        let model = prepared(&whole);
        let module = made(&model, &types, input)?;
        let package = format!("{}_types", naming::snake(&model.name).trim_matches('_'));
        // qed's own types are packages beside its Rust and Lean, in
        // `generated/self`, for a distribution that holds several.
        let own = input.profile == "self";
        let root = if own { "python/" } else { "" };
        let mut emit = |path: &str, text: String| out.emit(format!("{root}{path}"), text);
        if !own {
            emit("pyproject.toml", pyproject(&model, &package))?;
            emit(".gitignore", "__pycache__/\n*.egg-info/\n".into())?;
        }
        emit(
            &format!("{package}/__init__.py"),
            init(&model, &module, &types),
        )?;
        emit(&format!("{package}/py.typed"), String::new())?;
        emit(&format!("{package}/values.py"), VALUES.into())?;
        emit(&format!("{package}/codec.py"), codec(types.json))?;
        emit(&format!("{package}/model.py"), printed(&module)?)
    }
}

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("python-types: {e}"))
}

/// The model with what a transformation cannot compute: the pattern of each
/// format as one text, its regular expression, and each unit named as a
/// type is (`square metres with 2 decimals` is `SquareMetres`).
fn prepared(model: &Model) -> Model {
    let mut model = model.clone();
    for f in &mut model.formats {
        f.pattern = f.pattern.as_ref().map(|p| Pattern::PatternText {
            text: pattern::regex(p),
        });
    }
    let name = |unit: &mut Unit, decimals: Option<i64>| {
        let bare = match decimals {
            Some(d) => unit.name.trim_end_matches(&format!(" with {d} decimals")),
            None => &unit.name,
        };
        let words = bare.split(|c: char| !c.is_ascii_alphanumeric());
        unit.name = words
            .filter_map(|w| Some((w.chars().next()?, w)))
            .map(|(first, w)| format!("{}{}", first.to_ascii_uppercase(), &w[1..]))
            .collect();
    };
    for a in model.classes.iter_mut().flat_map(|c| &mut c.attrs) {
        if let Some(u) = &mut a.unit {
            name(u, a.decimals);
        }
    }
    model
}

/// The module of the types, as an instance of `model/self/python.tuml`.
fn made(model: &Model, types: &Types, input: &Input<'_>) -> Result<Value, CartridgeError> {
    static DATA: LazyLock<Transformation> = LazyLock::new(|| {
        tuml::transformation::parse(include_str!(
            "../../../../model/transformations/data-types.tuml"
        ))
        .unwrap_or_else(|e| panic!("model/transformations/data-types.tuml: {e}"))
    });
    static PYTHON: LazyLock<Transformation> = LazyLock::new(|| {
        tuml::transformation::parse(include_str!(
            "../../../../model/transformations/python-types.tuml"
        ))
        .unwrap_or_else(|e| panic!("model/transformations/python-types.tuml: {e}"))
    });
    // The settings are the profile's, or the defaults without one.
    let mut profile = input.settings.cloned().unwrap_or_else(|| qed_mda::Profile {
        name: input.profile.into(),
        ..qed_mda::Profile::parse("name = \"types\"\ncartridges = []").expect("a profile")
    });
    profile.types = Some(types.clone());
    let source = serde_json::to_value(model).map_err(fail)?;
    let data = qed_transform::run(
        &DATA,
        &[metamodels::qed(), metamodels::profile()],
        metamodels::data_types(),
        &[
            source.clone(),
            serde_json::to_value(profile.to_model()).map_err(fail)?,
        ],
    )
    // A refusal says its element first, one a line.
    .map_err(CartridgeError::Transformation)?;
    qed_transform::run(
        &PYTHON,
        &[
            metamodels::data_types(),
            metamodels::qed(),
            metamodels::target(),
        ],
        metamodels::python(),
        &[
            data,
            source,
            serde_json::to_value(targets::python()).map_err(fail)?,
        ],
    )
    .map_err(CartridgeError::Transformation)
}

fn printed(module: &Value) -> Result<String, CartridgeError> {
    static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
        parse_ebnf(
            "python.print",
            include_str!("../../../../model/grammar/python.print.ebnf"),
        )
        .unwrap_or_else(|e| panic!("model/grammar/python.print.ebnf: {e}"))
    });
    unparse::print(&GRAMMAR, "module", module).map_err(fail)
}

fn codec(json: Json) -> String {
    let (shape, canonical) = match json {
        Json::Tagged => (
            "The shape is that of qed's services: names in snake case, the kind of an object\n\
             of one of several kinds under `kind`, a decimal as a text, a moment as\n\
             `2026-12-24T09:30:00Z` and a day as `2026-12-24`.",
            "False",
        ),
        Json::Canonical => (
            "The shape is that of qed's own data, byte for byte as qed writes it: names as\n\
             the model has them (`irVersion`), keys sorted, `null` for what is absent, an\n\
             object of one of several kinds under the name of its kind\n\
             (`{\"PrimTypeRef\": {...}}`).",
            "True",
        ),
    };
    CODEC
        .replace("@SHAPE@", shape)
        .replace("@CANONICAL@", canonical)
}

/// `__init__.py`: every name of the package, from one place.
fn init(model: &Model, module: &Value, types: &Types) -> String {
    let mut own: Vec<String> = Vec::new();
    for item in module["items"].as_array().into_iter().flatten() {
        for (field, kind) in [("target", "Definition"), ("name", "ClassItem")] {
            own.extend(item[kind][field].as_str().map(str::to_string));
        }
    }
    let codec = ["DecodeError", "decode", "encode", "from_data", "to_data"];
    let values = ["InvalidValueError", "Personal"];
    let texts = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let modules = [
        ("codec", texts(&codec)),
        ("model", own),
        ("values", texts(&values)),
    ];
    let mut all = Vec::new();
    let mut text = qed_cartridge_api::python_layout::doc(
        &format!(
            "The types of the data of the model {} (version {}).\n\n`decode(CLASS, text)` reads an object from JSON and `encode(object)` writes it.{}\n\nGenerated by qed (cartridge `python-types`) from the model; do not edit.",
            model.name,
            model.version,
            match types.checks {
                true => "",
                false => " Neither checks a rule of the model.",
            }
        ),
        "",
    ) + "\n";
    for (module, mut names) in modules {
        names.sort_by_key(|n| (order(n), n.to_lowercase(), n.clone()));
        if !names.is_empty() {
            text += &import_from(&format!(".{module}"), &names);
        }
        all.extend(names);
    }
    all.sort_by_key(|n| (order(n), n.clone()));
    let names = all.iter().map(|n| lit(n).into()).collect();
    text + "\n" + &statement("", "__all__ = ", &list(names))
}

/// Where ruff sorts a name: constants, then classes, then functions.
fn order(name: &str) -> u8 {
    match name {
        n if n.len() > 1 && !n.contains(|c: char| c.is_ascii_lowercase()) => 0,
        n if n.starts_with(|c: char| c.is_ascii_uppercase()) => 1,
        _ => 2,
    }
}

fn pyproject(model: &Model, package: &str) -> String {
    format!(
        "# Generated by qed (cartridge `python-types`) from the model; do not edit.\n\
         [project]\n\
         name = {name}\n\
         version = \"{version}.0.0\"\n\
         description = {description}\n\
         requires-python = \">=3.10\"\n\
         dependencies = [\"annotated-types>=0.6,<1\"]\n\
         \n\
         [build-system]\n\
         requires = [\"setuptools>=69\"]\n\
         build-backend = \"setuptools.build_meta\"\n\
         \n\
         [tool.setuptools]\n\
         packages = [\"{package}\"]\n\
         \n\
         [tool.setuptools.package-data]\n\
         {package} = [\"py.typed\"]\n",
        name = lit(&package.replace('_', "-")),
        version = model.version,
        description = lit(&format!("The types of the model {}", model.name)),
    )
}
