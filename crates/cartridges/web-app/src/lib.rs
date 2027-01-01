//! The `web-app` cartridge: an interactive web application over a versioned
//! document that a closed set of typed commands changes (step 51d,
//! docs/guide/web-applications.md), as static files in strict TypeScript.
//!
//! The application is a model of instances of `model/self/application.tuml`,
//! its data the classes of another model. One transformation written in qed,
//! `model/transformations/web-app.tuml`, checks each name the application
//! gives and writes it as data (`src/application.ts`, printed by
//! `model/grammar/typescript.print.ebnf`); the types of the data are those of
//! `typescript-types`. A small runtime, the same for every application and
//! kept in `templates/runtime`, shows it with React: so nothing of a framework
//! is in the model, the transformation or the grammar.
//!
//! Written in Rust: the classes an application reaches, since classes may hold
//! each other and a transformation has no way to walk a cycle; the names in the
//! path of an operation, since a transformation does not take a text apart; and
//! `src/tokens.css`, a list of names and values ([`tokens`]).

mod tokens;

use std::collections::BTreeSet;
use std::sync::LazyLock;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input, data_types, targets};
use qed_cartridge_typescript_types as types;
use qed_mda::Profile;
use qed_mda::profile::{Json, Types};
use qed_model::ir::{AttrKind, Attribute, Model, Sensitivity, TypeRef};
use qed_model::transformation::Transformation;
use qed_model::{metamodels, naming, objects, tuml};
use serde_json::Value;

pub struct WebApp;

/// What is the same for every application, by its path.
const FIXED: &[(&str, &str)] = &[
    (
        "src/runtime/answers.tsx",
        include_str!("../templates/runtime/answers.tsx"),
    ),
    (
        "src/runtime/commands.tsx",
        include_str!("../templates/runtime/commands.tsx"),
    ),
    (
        "src/runtime/component.ts",
        include_str!("../templates/runtime/component.ts"),
    ),
    (
        "src/runtime/declare.ts",
        include_str!("../templates/runtime/declare.ts"),
    ),
    (
        "src/runtime/form.tsx",
        include_str!("../templates/runtime/form.tsx"),
    ),
    (
        "src/runtime/lists.tsx",
        include_str!("../templates/runtime/lists.tsx"),
    ),
    (
        "src/runtime/names.ts",
        include_str!("../templates/runtime/names.ts"),
    ),
    (
        "src/runtime/outline.tsx",
        include_str!("../templates/runtime/outline.tsx"),
    ),
    (
        "src/runtime/outside.tsx",
        include_str!("../templates/runtime/outside.tsx"),
    ),
    (
        "src/runtime/page.tsx",
        include_str!("../templates/runtime/page.tsx"),
    ),
    (
        "src/runtime/search.tsx",
        include_str!("../templates/runtime/search.tsx"),
    ),
    (
        "src/runtime/service.ts",
        include_str!("../templates/runtime/service.ts"),
    ),
    (
        "src/runtime/entries.tsx",
        include_str!("../templates/runtime/entries.tsx"),
    ),
    (
        "src/runtime/stacks.tsx",
        include_str!("../templates/runtime/stacks.tsx"),
    ),
    (
        "src/runtime/settings.tsx",
        include_str!("../templates/runtime/settings.tsx"),
    ),
    (
        "src/runtime/state.ts",
        include_str!("../templates/runtime/state.ts"),
    ),
    (
        "src/runtime/values.ts",
        include_str!("../templates/runtime/values.ts"),
    ),
    (
        "src/runtime/words.ts",
        include_str!("../templates/runtime/words.ts"),
    ),
    (
        "src/runtime/wire.ts",
        include_str!("../templates/runtime/wire.ts"),
    ),
    ("src/kit.ts", include_str!("../templates/kit.ts")),
    ("src/style.css", include_str!("../templates/style.css")),
    ("tsconfig.json", include_str!("../templates/tsconfig.json")),
    (".gitignore", "node_modules/\ndist/\n"),
];

impl Cartridge for WebApp {
    fn id(&self) -> &'static str {
        "web-app"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["web"]
    }
    /// Personal data is shown to who the service gives it to, and kept out of
    /// logs, errors and addresses.
    fn protects(&self) -> &'static [Sensitivity] {
        &[Sensitivity::Personal]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let model = input.model;
        let application = the_application(model)?;
        paths_name_values(model, &application)?;
        wordings_hold_values(&application)?;
        let data = reached(model, &application);

        let mut profile = input.settings.cloned().unwrap_or_else(|| {
            Profile::parse("name = \"web\"\ncartridges = []").expect("a profile")
        });
        // The data is what the service takes and gives, no more: an object has
        // an identifier when its class says so.
        profile.types = Some(Types {
            models: Vec::new(),
            json: Json::Tagged,
            identity: false,
            checks: true,
        });
        let of_data = Input {
            model: &data,
            settings: Some(&profile),
            used: &[],
            ..*input
        };
        if let Some(made) = data_types::made(&of_data)? {
            types::modules(&made, "src/model", out)?;
        }
        out.emit(
            "src/application.ts",
            types::printed(&module(&application, model, &data)?)?,
        )?;

        let title = text(&application, "title");
        let package = naming::kebab(&model.name);
        let description = format!("{title}; generated by qed (cartridge `web-app`), do not edit");
        let json = |s: &str| serde_json::to_string(s).expect("a string is JSON");
        for (path, template) in [
            ("package.json", include_str!("../templates/package.json")),
            (
                "package-lock.json",
                include_str!("../templates/package-lock.json"),
            ),
        ] {
            let filled = template
                .replace("\"@NAME@\"", &json(&package))
                .replace("\"@VERSION@\"", &json(&format!("{}.0.0", model.version)))
                .replace("\"@DESCRIPTION@\"", &json(&description));
            out.emit(path, filled)?;
        }
        let policy = policy(&application);
        out.emit(
            "index.html",
            include_str!("../templates/index.html")
                .replace("@POLICY@", &policy)
                .replace("@TITLE@", &escaped(title)),
        )?;
        out.emit("headers.json", headers(&policy))?;
        let components = match &profile.web {
            Some(web) => web.components.as_str(),
            None => "./components.ts",
        };
        out.emit(
            "src/main.ts",
            include_str!("../templates/main.ts").replace("\"@COMPONENTS@\"", &json(components)),
        )?;
        let served_at = served_at(&profile)?;
        out.emit(
            "vite.config.ts",
            include_str!("../templates/vite.config.ts").replace("\"@BASE@\"", &json(served_at)),
        )?;
        out.emit("src/tokens.css", tokens::css(model)?)?;
        for (path, contents) in FIXED {
            out.emit(*path, *contents)?;
        }
        Ok(())
    }
}

/// The path of the files, as the build writes it in the page.
fn served_at(profile: &Profile) -> Result<&str, CartridgeError> {
    let at = (profile.web.as_ref()).and_then(|w| w.served_at.as_deref());
    let at = at.unwrap_or("./");
    let plain = |c: char| c.is_ascii_alphanumeric() || "/-_".contains(c);
    let good =
        at.starts_with('/') && at.ends_with('/') && !at.contains("//") && at.chars().all(plain);
    if at == "./" || good {
        return Ok(at);
    }
    Err(unsupported(
        "web",
        format!(
            "`served_at` is `{at}`: write a path of letters, digits, `-` and `_` between `/` (`/plans/`)"
        ),
    ))
}

fn unsupported(element: &str, reason: impl Into<String>) -> CartridgeError {
    CartridgeError::Unsupported {
        element: element.to_string(),
        reason: reason.into(),
    }
}

fn fail(e: impl std::fmt::Display) -> CartridgeError {
    CartridgeError::Transformation(format!("web-app: {e}"))
}

fn text<'v>(object: &'v Value, name: &str) -> &'v str {
    object[name].as_str().unwrap_or_default()
}

/// The one application of the model, as an instance of
/// `model/self/application.tuml`.
fn the_application(model: &Model) -> Result<Value, CartridgeError> {
    let mut all = (model.instances.iter()).filter(|i| i.class == "WebApplication");
    match (all.next(), all.next()) {
        (Some(one), None) => objects::canonical(model, &one.name).map_err(fail),
        (None, _) => Err(unsupported(
            &model.name,
            "it has no application: a model of one uses `Application` and has `The WebApplication NAME has: …`",
        )),
        (Some(_), Some(other)) => Err(unsupported(
            &other.name,
            "a model has one WebApplication: write the other in a model of its own",
        )),
    }
}

/// Every `{name}` in the path of an operation is a value of what it takes,
/// one value that is always there, by its name in JSON.
fn paths_name_values(model: &Model, application: &Value) -> Result<(), CartridgeError> {
    let service = &application["service"];
    let wire = |element: &str| {
        let mut all = service["names"].as_array().into_iter().flatten();
        all.find(|n| n["element"] == element)
            .map(|n| text(n, "name").to_string())
    };
    for operation in service["operations"].as_array().into_iter().flatten() {
        let (id, path) = (text(operation, "id"), text(operation, "path"));
        let class = (model.classes.iter()).find(|c| c.id == text(operation, "accepts"));
        for part in path.split('{').skip(1) {
            let Some((name, _)) = part.split_once('}') else {
                return Err(unsupported(
                    id,
                    format!("its path `{path}` has a `{{` alone"),
                ));
            };
            let value = class
                .into_iter()
                .flat_map(|c| &c.attrs)
                .find(|a| wire(&a.id).unwrap_or_else(|| naming::snake(&a.name)) == name);
            let single = |a: &&Attribute| {
                a.multiplicity.lower == 1
                    && a.multiplicity.upper == Some(1)
                    && !(matches!(a.r#type, TypeRef::ClassTypeRef { .. })
                        && a.kind == AttrKind::Value)
            };
            if value.filter(single).is_none() {
                return Err(unsupported(
                    id,
                    format!(
                        "`{{{name}}}` in its path is no single value of what it takes, by its name in JSON"
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Every way to write a value has a place for it.
fn wordings_hold_values(application: &Value) -> Result<(), CartridgeError> {
    for one in application["wordings"].as_array().into_iter().flatten() {
        let shows = text(one, "shows");
        if !shows.is_empty() && !shows.contains("{0}") {
            return Err(unsupported(
                text(one, "element"),
                format!("`shows` is `{shows}`: write `{{0}}` where the value goes"),
            ));
        }
    }
    Ok(())
}

/// The model of the data the application sends, receives and gives its
/// components, with its flow and its actors: the classes it names and all they
/// lead to. The service may have hundreds more.
fn reached(model: &Model, application: &Value) -> Model {
    let mut names: BTreeSet<&str> = BTreeSet::new();
    let service = &application["service"];
    let operations = service["operations"].as_array().into_iter().flatten();
    let outside = application["outsideComponents"].as_array();
    names.extend(operations.flat_map(|o| [text(o, "accepts"), text(o, "answers")]));
    names.insert(text(service, "refusal"));
    names.extend(
        (outside.into_iter().flatten())
            .flat_map(|c| [text(c, "inputs"), text(c, "events"), text(c, "commands")]),
    );
    let mut found: BTreeSet<&str> = names
        .iter()
        .copied()
        .filter(|n| model.classes.iter().any(|c| c.id == **n))
        .collect();
    let mut todo: Vec<&str> = found.iter().copied().collect();
    let mut enums: BTreeSet<&str> = BTreeSet::new();
    while let Some(id) = todo.pop() {
        let class = model.classes.iter().find(|c| c.id == id);
        let kinds = model.classes.iter().filter(|c| {
            (c.superclass.as_deref()) == Some(id)
                || class.is_some_and(|x| x.superclass.as_deref() == Some(c.id.as_str()))
        });
        let held = (class.iter())
            .flat_map(|c| &c.attrs)
            .filter_map(|a| match &a.r#type {
                TypeRef::ClassTypeRef { target } => Some(target.as_str()),
                TypeRef::EnumTypeRef { target } => {
                    enums.insert(target);
                    None
                }
                _ => None,
            });
        let more: Vec<&str> = kinds.map(|c| c.id.as_str()).chain(held).collect();
        todo.extend(more.into_iter().filter(|id| found.insert(id)));
    }
    Model {
        classes: (model.classes.iter())
            .filter(|c| found.contains(c.id.as_str()))
            .cloned()
            .collect(),
        enums: (model.enums.iter())
            .filter(|e| enums.contains(e.id.as_str()))
            .cloned()
            .collect(),
        associations: Vec::new(),
        operations: Vec::new(),
        queries: Vec::new(),
        requirements: Vec::new(),
        instances: Vec::new(),
        rights: Vec::new(),
        scenarios: Vec::new(),
        examples: Vec::new(),
        ..model.clone()
    }
}

/// `src/application.ts`, as an instance of `model/self/typescript.tuml`.
fn module(application: &Value, model: &Model, data: &Model) -> Result<Value, CartridgeError> {
    static APPLICATION: LazyLock<Transformation> = LazyLock::new(|| {
        tuml::transformation::parse(include_str!(
            "../../../../model/transformations/web-app.tuml"
        ))
        .unwrap_or_else(|e| panic!("model/transformations/web-app.tuml: {e}"))
    });
    let mut source = data.clone();
    let flow = text(application, "flow");
    if !source.classes.iter().any(|c| c.id == flow) {
        source
            .classes
            .extend(model.classes.iter().filter(|c| c.id == flow).cloned());
    }
    // `metres with 2 decimals`: the decimals are said apart.
    for a in source.classes.iter_mut().flat_map(|c| &mut c.attrs) {
        if let (Some(unit), Some(decimals)) = (&mut a.unit, a.decimals) {
            let bare = unit
                .name
                .trim_end_matches(&format!(" with {decimals} decimals"));
            unit.name = bare.to_string();
        }
    }
    qed_transform::run(
        &APPLICATION,
        &[
            metamodels::application(),
            metamodels::qed(),
            metamodels::target(),
        ],
        metamodels::typescript(),
        &[
            application.clone(),
            serde_json::to_value(&source).map_err(fail)?,
            serde_json::to_value(targets::typescript()).map_err(fail)?,
        ],
    )
    .map_err(CartridgeError::Transformation)
}

/// What the page may load and do: its own files and its own service, nothing
/// written inside the page, nothing from elsewhere.
fn policy(application: &Value) -> String {
    let outside = application["outsideComponents"].as_array();
    let workers = (outside.into_iter().flatten()).any(|c| c["workers"] == true);
    let mut all = vec![
        "default-src 'none'",
        "script-src 'self'",
        "style-src 'self'",
        "img-src 'self'",
        "font-src 'self'",
        "connect-src 'self'",
        "base-uri 'none'",
        "form-action 'none'",
        "object-src 'none'",
        "require-trusted-types-for 'script'",
    ];
    // A worker starts from an address that the page's one policy has let
    // through (`src/runtime/component.ts`); any other page has none.
    if workers {
        all.insert(6, "worker-src 'self'");
        all.push("trusted-types application-worker");
    } else {
        all.push("trusted-types 'none'");
    }
    all.join("; ")
}

/// The headers whoever serves the files sends with them: the policy again,
/// with what a page cannot say of itself.
fn headers(policy: &str) -> String {
    let all = [
        (
            "Content-Security-Policy",
            format!("{policy}; frame-ancestors 'none'"),
        ),
        ("Cross-Origin-Opener-Policy", "same-origin".to_string()),
        ("Cross-Origin-Resource-Policy", "same-origin".to_string()),
        ("Referrer-Policy", "no-referrer".to_string()),
        ("X-Content-Type-Options", "nosniff".to_string()),
    ];
    let lines: Vec<String> = all
        .iter()
        .map(|(name, value)| format!("  \"{name}\": \"{value}\""))
        .collect();
    format!("{{\n{}\n}}\n", lines.join(",\n"))
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
