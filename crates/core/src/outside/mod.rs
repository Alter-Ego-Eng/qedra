//! Cartridges written in qed and kept outside it (step 50): metamodels,
//! transformations, printing grammars and target models that a profile
//! names (`[outside.NAME]`), read and checked each time they run. Nothing
//! of them is compiled, and they run no code: what they may read is beside
//! the profile, and what they give is a value or a text.
//!
//! [`load`] reads and checks every part and says all that is wrong, where it
//! is written; [`Loaded::run`] makes the files.

use std::collections::BTreeMap;

use qed_cartridge_api::{bounded, procedure, targets};
use qed_mda::Profile;
use qed_mda::outside::{Mark, Outside, Printed, Step};
use qed_model::conform::Metamodel;
use qed_model::grammar::{self, printing, unparse};
use qed_model::grammars::PrintingGrammar;
use qed_model::ir::{Model, Sensitivity, Severity, TypeRef};
use qed_model::target::Target;
use qed_model::transformation::Transformation;
use qed_model::tuml::{self, workspace::Directory};
use qed_model::{metamodels, naming};
use serde_json::{Value, json};

use crate::gate::{Question, Tools, canonical_text};
use crate::generating::{Files, cartridge_refusals};
use crate::{Error, Result, Workspace, contract, limits};

pub(crate) mod places;
mod unused;

use places::Problems;
pub use places::told;

/// How deep a sentence of an outside model or transformation may nest: as
/// deep as a text the library reads.
pub(crate) const NESTING: usize = 300;

/// A cartridge read and checked, ready to run.
pub struct Loaded {
    name: String,
    settings: Outside,
    target: Option<Target>,
    data: BTreeMap<String, (Model, Value)>,
    steps: Vec<LoadedStep>,
    /// The grammar of each file, by its path.
    grammars: BTreeMap<String, Grammar>,
    /// The metamodels of its own, by name, with their files.
    metamodels: BTreeMap<String, (String, Model)>,
    /// The output's path of each text copied, and the text.
    copies: Vec<(String, String)>,
    /// What is worth a look and stops nothing.
    pub warnings: Vec<Value>,
}

struct LoadedStep {
    step: Step,
    file: String,
    text: String,
    transformation: Transformation,
    sources: Vec<Model>,
    target: Model,
    /// The label of the entry, as the transformation holds it.
    entry: Option<String>,
    /// The class of what it makes.
    makes: String,
}

struct Grammar {
    /// The metamodel it was checked against.
    metamodel: String,
    file: String,
    text: String,
    grammar: PrintingGrammar,
}

/// Why a cartridge made nothing.
pub enum Failure {
    /// It refuses the model: each element, with the reason.
    Refused(Vec<(String, String)>),
    /// One of its parts is wrong, or qed is asked for what is not there.
    Failed(Error),
}

impl From<Error> for Failure {
    fn from(e: Error) -> Failure {
        Failure::Failed(e)
    }
}

/// What a cartridge reads of the model it generates from.
pub struct Input<'a> {
    /// The model with what it uses, lowered, as generators read it.
    pub model: &'a Model,
    pub profile: &'a Profile,
}

/// Read and check the cartridge `name` of the profile.
pub fn load(ws: &Workspace, profile: &Profile, name: &str, tools: &Tools<'_>) -> Result<Loaded> {
    let settings = profile
        .outside
        .get(name)
        .ok_or_else(|| Error::Misuse(format!("the profile has no outside cartridge `{name}`")))?
        .clone();
    let beside = profile.file.as_deref().ok_or_else(|| {
        Error::Misuse(format!(
            "`{name}` is kept beside its profile, which was not read from a file"
        ))
    })?;
    let mut problems = Problems::new(name);
    let read = |path: &str| ws.text_beside(beside, path);
    let models = own_metamodels(&settings, &read, tools, &mut problems)?;
    problems.done()?;
    let target = own_target(&settings, &read, tools, &mut problems)?;
    let mut loaded = Loaded {
        name: name.to_string(),
        target,
        data: BTreeMap::new(),
        steps: Vec::new(),
        grammars: BTreeMap::new(),
        metamodels: models,
        copies: Vec::new(),
        warnings: Vec::new(),
        settings: settings.clone(),
    };
    loaded.read_data(&read, tools, &mut problems)?;
    for step in &settings.steps {
        loaded.read_step(step, &read, &mut problems)?;
    }
    // A file is checked against what its step makes: the steps first.
    problems.done()?;
    for file in &settings.files {
        loaded.read_grammar(file, &read, tools, &mut problems)?;
    }
    for (path, from) in &settings.copy {
        loaded.copies.push((path.clone(), read(from)?.1));
    }
    loaded.warnings = problems.done()?;
    Ok(loaded)
}

/// A data file read by a grammar, each given with its name.
#[cfg(feature = "records")]
fn data_value(
    (grammar, rules): (&str, &str),
    model: &Model,
    (file, text): (&str, String),
    tools: &Tools<'_>,
) -> Result<Value> {
    let reader = crate::data::reader(grammar, rules, model, tools)?;
    Ok(crate::data::document(&reader, file, text)?.value())
}

#[cfg(not(feature = "records"))]
fn data_value(
    (grammar, _): (&str, &str),
    _: &Model,
    (file, _): (&str, String),
    _: &Tools<'_>,
) -> Result<Value> {
    Err(Error::Misuse(format!(
        "{file} cannot be read by {grammar}: qed was built without the feature `records`"
    )))
}

type Read<'a> = dyn Fn(&str) -> Result<(String, String)> + 'a;

/// The transformation of that name that a step's uses (`Reading` in
/// `reading.tuml`): beside it, then among qed's own.
fn used(
    step: &Step,
    read: &Read<'_>,
    name: &str,
) -> Option<std::result::Result<Transformation, String>> {
    let file = format!("{}.tuml", qed_model::naming::kebab(name));
    let path = match step.transformation.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/{file}"),
        None => file,
    };
    let Ok((path, text)) = read(&path) else {
        return qed_transform::built_in(name);
    };
    Some(match limits::nesting(&path, &text, false, NESTING) {
        Err(e) => Err(format!("{path}: {e}")),
        Ok(()) => tuml::transformation::parse(&text).map_err(|e| format!("{path}: {e}")),
    })
}

/// The metamodels of the cartridge, each with those it uses, passed by the
/// gate as any model.
fn own_metamodels(
    settings: &Outside,
    read: &Read<'_>,
    tools: &Tools<'_>,
    problems: &mut Problems,
) -> Result<BTreeMap<String, (String, Model)>> {
    let mut texts = Vec::new();
    for path in &settings.metamodels {
        let (file, text) = read(path)?;
        limits::nesting(&file, &text, false, NESTING)?;
        texts.push((file, text));
    }
    let directory = Directory::of_texts(texts.iter().map(|(f, t)| (f.into(), t.clone())));
    let mut out = BTreeMap::new();
    for (file, text) in &texts {
        let used = match tuml::workspace::used_models_among(&directory, text.clone()) {
            Ok(used) => used,
            Err(e) => {
                problems.at(file, 1, 1, "Read", e);
                continue;
            }
        };
        let (model, map) = match tuml::parse_all_with(text, &used) {
            Ok(m) => m,
            Err(errors) => {
                for e in errors {
                    problems.at(file, e.pos.line, e.pos.column, "Read", e.message);
                }
                continue;
            }
        };
        let composed = tuml::workspace::compose(&model, &used);
        for d in tools.model(&composed)?.unwrap_or_default() {
            let at = map.get(&d.element).map_or((1, 1), |p| (p.line, p.column));
            problems.gate(file, at, &d);
        }
        if out
            .insert(model.name.clone(), (file.clone(), composed))
            .is_some()
        {
            problems.at(
                file,
                1,
                1,
                "Read",
                format!("two metamodels are called {}", model.name),
            );
        }
    }
    Ok(out)
}

/// The target model the cartridge follows, passed by the target gate.
fn own_target(
    settings: &Outside,
    read: &Read<'_>,
    tools: &Tools<'_>,
    problems: &mut Problems,
) -> Result<Option<Target>> {
    let Some(name) = &settings.target else {
        return Ok(None);
    };
    if !name.ends_with(".tuml") {
        return match targets::by_name(name) {
            Some(t) => Ok(Some(t.clone())),
            None => Err(Error::Misuse(format!(
                "qed has no target model `{name}`; one of your own is named by its path, which ends with .tuml"
            ))),
        };
    }
    let (file, text) = read(name)?;
    limits::nesting(&file, &text, false, NESTING)?;
    let target = tuml::target::parse(&text).map_err(|e| Error::unread_at(&file, &e))?;
    for d in tools.target(&target)?.unwrap_or_default() {
        problems.gate(&file, (1, 1), &d);
    }
    Ok(Some(target))
}

impl Loaded {
    /// The metamodel of that name: the cartridge's own, then qed's.
    fn metamodel(&self, name: &str) -> Option<&Model> {
        self.metamodels
            .get(name)
            .map(|(_, m)| m)
            .or_else(|| metamodels::named(name))
    }

    fn read_data(
        &mut self,
        read: &Read<'_>,
        tools: &Tools<'_>,
        problems: &mut Problems,
    ) -> Result<()> {
        for d in &self.settings.data.clone() {
            let Some(model) = self.metamodel(&d.metamodel).cloned() else {
                return Err(Error::Misuse(format!(
                    "the data `{}` is of the metamodel {}, which is not among `metamodels`",
                    d.name, d.metamodel
                )));
            };
            let (file, text) = read(&d.file)?;
            let value = match &d.grammar {
                Some(g) => {
                    let (g_file, g_text) = read(g)?;
                    data_value((&g_file, &g_text), &model, (&file, text), tools)?
                }
                None => serde_json::from_str(&text)
                    .map_err(|e| e.to_string())
                    .and_then(|v| Metamodel::new(&model).instance(&v))
                    .unwrap_or_else(|e| {
                        problems.at(&file, 1, 1, "Read", e);
                        Value::Null
                    }),
            };
            self.data.insert(d.name.clone(), (model, value));
        }
        Ok(())
    }

    /// The metamodel an input is an instance of, when it does not depend on
    /// the transformation that reads it.
    fn input_metamodel(&self, input: &str) -> Option<&str> {
        let own = qed_mda::outside::INPUTS.iter().find(|(n, _)| *n == input);
        match own {
            Some((_, of)) => *of,
            None => self
                .data
                .get(input)
                .map(|(m, _)| m.name.as_str())
                .or_else(|| {
                    self.steps
                        .iter()
                        .find(|s| s.step.name == input)
                        .map(|s| s.target.name.as_str())
                }),
        }
    }

    fn read_step(&mut self, step: &Step, read: &Read<'_>, problems: &mut Problems) -> Result<()> {
        let (file, text) = read(&step.transformation)?;
        limits::nesting(&file, &text, false, NESTING)?;
        let t = match tuml::transformation::parse_all(&text) {
            Ok(t) => t,
            Err(errors) => {
                for e in errors {
                    problems.at(&file, e.pos.line, e.pos.column, "Read", e.message);
                }
                return Ok(());
            }
        };
        // Those it uses: beside it, then among qed's own.
        let t = match qed_transform::using(t, &|name| used(step, read, name)) {
            Ok(t) => t,
            Err(e) => {
                problems.at(&file, 1, 1, "Read", e);
                return Ok(());
            }
        };
        let Some(makes) = &t.target else {
            let why = format!(
                "{} names no target metamodel (`from … to …`): a step makes an instance of one",
                t.name
            );
            problems.at(&file, 1, 1, "Read", why);
            return Ok(());
        };
        let mut missing = false;
        let mut find = |name: &String| {
            let found = self.metamodel(name).cloned();
            if found.is_none() {
                missing = true;
                problems.at(
                    &file,
                    1,
                    1,
                    "Read",
                    format!("no metamodel {name}: add its file to `metamodels`"),
                );
            }
            found
        };
        let sources: Vec<Model> = t.sources.iter().filter_map(&mut find).collect();
        let target = find(makes);
        let (Some(target), false) = (target, missing) else {
            return Ok(());
        };
        if step.inputs.len() != t.sources.len() {
            problems.at(
                &file,
                1,
                1,
                "Read",
                format!(
                    "{} reads an instance of each of {}, and the step `{}` gives {} inputs",
                    t.name,
                    t.sources.join(", "),
                    step.name,
                    step.inputs.len()
                ),
            );
            return Ok(());
        }
        for (input, source) in step.inputs.iter().zip(&t.sources) {
            let of = self.input_metamodel(input);
            if of.is_some_and(|m| m != source) {
                problems.at(
                    &file,
                    1,
                    1,
                    "Read",
                    format!(
                        "the step `{}` gives `{input}`, an instance of {}, where {} reads one of {source}",
                        step.name,
                        of.unwrap_or_default(),
                        t.name
                    ),
                );
                return Ok(());
            }
        }
        let refs: Vec<&Model> = sources.iter().collect();
        if let Err(e) = qed_transform::check(&t, &refs, &target) {
            let (line, column) = places::in_transformation(&text, &e);
            problems.own(&file, line, column, e);
            return Ok(());
        }
        let entry = step.entry.as_ref().map(|label| {
            let words = label.split_whitespace().filter(|w| *w != "the");
            tuml::names::camel(&words.map(String::from).collect::<Vec<_>>())
        });
        let first = t
            .mappings
            .iter()
            .find(|m| entry.is_none() || m.label == entry);
        let Some(first) = first else {
            problems.own(
                &file,
                1,
                1,
                match &step.entry {
                    Some(l) => format!("{} has no mapping labelled `{l}`", t.name),
                    None => format!("{} has no mapping", t.name),
                },
            );
            return Ok(());
        };
        self.steps.push(LoadedStep {
            makes: first.made.clone(),
            step: step.clone(),
            file,
            text,
            transformation: t,
            sources,
            target,
            entry,
        });
        Ok(())
    }

    /// The step that makes what a file prints.
    fn step_of(&self, file: &Printed) -> Option<&LoadedStep> {
        let of = self.settings.step_of(file);
        self.steps.iter().find(|s| s.step.name == of)
    }

    /// The class of what a file prints: what its step makes, or the
    /// elements of one of its lists.
    fn printed(&self, file: &Printed) -> std::result::Result<(Model, String), String> {
        let step = self.step_of(file).ok_or("its step was not read")?;
        let model = Metamodel::new(&step.target);
        let class = match &file.each {
            None => step.makes.clone(),
            Some(list) => {
                let name = attribute_name(list);
                let a = model
                    .attribute(&step.makes, &name)
                    .filter(|a| a.multiplicity.upper != Some(1))
                    .ok_or_else(|| {
                        format!(
                            "the {} that `{}` makes has no list `{list}`",
                            step.makes, step.step.name
                        )
                    })?;
                match &a.r#type {
                    TypeRef::ClassTypeRef { target } => target.clone(),
                    _ => return Err(format!("the elements of `{list}` are no objects")),
                }
            }
        };
        Ok((step.target.clone(), class))
    }

    fn read_grammar(
        &mut self,
        file: &Printed,
        read: &Read<'_>,
        tools: &Tools<'_>,
        problems: &mut Problems,
    ) -> Result<()> {
        let (model, class) = match self.printed(file) {
            Ok(p) => p,
            Err(e) => return Err(Error::Misuse(format!("the file {:?}: {e}", file.path))),
        };
        let (name, text) = read(&file.grammar)?;
        let known = self.grammars.get(&file.grammar);
        let g = match known.filter(|g| g.metamodel == model.name) {
            Some(g) => g.grammar.clone(),
            None => {
                let first = known.is_none();
                match grammar_of(&name, &text, &model, tools, problems, first)? {
                    Some(g) => g,
                    None => return Ok(()),
                }
            }
        };
        let rule = file.rule.as_deref().unwrap_or(&g.start);
        let metamodel = Metamodel::new(&model);
        match g.rules.iter().find(|r| r.name == rule) {
            None => problems.own(&name, 1, 1, format!("the grammar has no rule {rule}")),
            Some(r) => {
                let returns = r.returns.as_deref().unwrap_or_default();
                if !metamodel.is_a(&class, returns) {
                    problems.own(
                        &name,
                        places::of_rule(&text, rule),
                        1,
                        format!(
                            "the rule {rule} prints a {returns}, and the file {:?} is a {class}",
                            file.path
                        ),
                    );
                }
            }
        }
        self.grammars.insert(
            file.grammar.clone(),
            Grammar {
                metamodel: model.name,
                file: name,
                text,
                grammar: g,
            },
        );
        Ok(())
    }

    /// The files the cartridge makes of a model.
    pub fn run(&self, input: &Input<'_>) -> std::result::Result<Files, Failure> {
        let protects: Vec<Sensitivity> = self
            .settings
            .protects
            .iter()
            .map(|m| match m {
                Mark::Personal => Sensitivity::Personal,
                Mark::Secret => Sensitivity::Secret,
            })
            .collect();
        if let Some(e) = qed_cartridge_api::unprotected(input.model, &protects, &self.name) {
            return Err(Failure::Refused(cartridge_refusals(&e)));
        }
        let mut made: BTreeMap<&str, Value> = BTreeMap::new();
        for s in &self.steps {
            let mut inputs = Vec::new();
            for (i, source) in s.step.inputs.iter().zip(&s.sources) {
                inputs.push(match made.get(i.as_str()) {
                    Some(v) => v.clone(),
                    None => self.input(i, source, input)?,
                });
            }
            let refs: Vec<&Model> = s.sources.iter().collect();
            let v = qed_transform::run_or_refuse(
                &s.transformation,
                s.entry.as_deref(),
                &refs,
                &s.target,
                &inputs,
            )
            .map_err(|e| match e {
                qed_transform::Stopped::Refused(lines) => Failure::Refused(
                    lines
                        .iter()
                        .map(|l| {
                            let (element, reason) = l.split_once(": ").unwrap_or(("", l));
                            // An object without an identifier is called by its
                            // class and its name; an instance of a model is known
                            // by its name alone.
                            let element = element.strip_prefix("instance ").unwrap_or(element);
                            (element.to_string(), reason.to_string())
                        })
                        .collect(),
                ),
                qed_transform::Stopped::Failed(why) => {
                    let (line, column) = places::in_transformation(&s.text, &why);
                    let mut p = Problems::new(&self.name);
                    p.own(&s.file, line, column, why);
                    Failure::Failed(p.error())
                }
            })?;
            made.insert(&s.step.name, v);
        }
        let mut out = Files::new();
        for f in &self.settings.files {
            self.print(f, &made[self.settings.step_of(f)], input.model, &mut out)?;
        }
        for (path, text) in &self.copies {
            put(&mut out, path, text.clone())?;
        }
        Ok(out)
    }

    /// An input that is no step's.
    fn input(
        &self,
        name: &str,
        source: &Model,
        input: &Input<'_>,
    ) -> std::result::Result<Value, Failure> {
        let refused = |e| Failure::Refused(cartridge_refusals(&e));
        let json = |v: serde_json::Result<Value>| {
            v.map_err(|e| Failure::Failed(Error::Fault(e.to_string())))
        };
        let target = || {
            self.target
                .as_ref()
                .ok_or_else(|| Failure::Failed(Error::Misuse("no target model is named".into())))
        };
        Ok(match name {
            "model" => json(serde_json::to_value(input.model))?,
            "profile" => json(serde_json::to_value(input.profile.to_model()))?,
            "target" => json(serde_json::to_value(target()?))?,
            "bounded" => json(serde_json::to_value(
                bounded::view(input.model, target()?).map_err(refused)?,
            ))?,
            "procedures" => json(serde_json::to_value(
                procedure::procedures(input.model, target()?).map_err(refused)?,
            ))?,
            "settings" => {
                let given = self.settings.settings_json().unwrap_or_else(|| json!({}));
                Metamodel::new(source).instance(&given).map_err(|e| {
                    Error::Misuse(format!(
                        "[outside.{}.settings] is no instance of {}: {e}",
                        self.name, source.name
                    ))
                })?
            }
            other => match self.data.get(other) {
                Some((_, v)) => v.clone(),
                None => return Err(Error::Fault(format!("no input {other}")).into()),
            },
        })
    }

    fn print(
        &self,
        file: &Printed,
        made: &Value,
        model: &Model,
        out: &mut Files,
    ) -> std::result::Result<(), Failure> {
        let g = &self.grammars[&file.grammar];
        let rule = file.rule.as_deref().unwrap_or(&g.grammar.start);
        let one = [made.clone()];
        let objects: &[Value] = match &file.each {
            None => &one,
            Some(list) => made[attribute_name(list)]
                .as_array()
                .map_or(&[], Vec::as_slice),
        };
        for v in objects {
            let path = named(&file.path, v, model).map_err(Error::Misuse)?;
            let text = unparse::print(&g.grammar, rule, v).map_err(|e| {
                let mut p = Problems::new(&self.name);
                p.own(
                    &g.file,
                    places::of_rule(&g.text, rule),
                    1,
                    format!("{e} (the file {path:?}): `qed grammar FILE --check --metamodel MODEL` says what no alternative prints"),
                );
                p.error()
            })?;
            put(out, &path, text)?;
        }
        Ok(())
    }
}

/// `tray items` or `tray_items`, as a model holds the name.
fn attribute_name(words: &str) -> String {
    let words = words.split([' ', '_']).filter(|w| !w.is_empty());
    tuml::names::camel(&words.map(String::from).collect::<Vec<_>>())
}

fn put(out: &mut Files, path: &str, text: String) -> Result<()> {
    if !qed_mda::outside::is_inside(path) {
        return Err(Error::Misuse(format!(
            "the path {path:?} is not a relative path within the output"
        )));
    }
    match out.insert(path.to_string(), text.into_bytes()) {
        None => Ok(()),
        Some(_) => Err(Error::Misuse(format!("the file {path:?} is written twice"))),
    }
}

/// `path` with its names in braces replaced: `{model}`, or an attribute of
/// what is printed, a text or a number.
fn named(path: &str, v: &Value, model: &Model) -> std::result::Result<String, String> {
    let mut out = String::new();
    let mut rest = path;
    while let Some((before, after)) = rest.split_once('{') {
        let (name, left) = after
            .split_once('}')
            .ok_or_else(|| format!("the path {path:?}: a `{{` is not closed"))?;
        out += before;
        if name == "model" {
            out += &naming::snake(&model.name);
        } else {
            // The fields of a kind stand under its name.
            let fields = match v.as_object() {
                Some(o) if o.len() == 1 && o.values().all(Value::is_object) => {
                    o.values().next().unwrap_or(v)
                }
                _ => v,
            };
            match &fields[attribute_name(name)] {
                Value::String(s) => out += s,
                Value::Number(n) => out += &n.to_string(),
                _ => {
                    return Err(format!(
                        "the path {path:?}: what is printed has no text `{name}`"
                    ));
                }
            }
        }
        rest = left;
    }
    Ok(out + rest)
}

/// The grammar in `text`, checked: that it reads, the grammar gate, and its
/// mapping to the metamodel. `first`: its warnings are told, once.
pub(crate) fn grammar_of(
    file: &str,
    text: &str,
    model: &Model,
    tools: &Tools<'_>,
    problems: &mut Problems,
    first: bool,
) -> Result<Option<PrintingGrammar>> {
    let stem = file.rsplit('/').next().unwrap_or(file);
    let g = match printing::parse_ebnf(stem.trim_end_matches(".ebnf"), text) {
        Ok(g) => g,
        Err(e) => {
            // `line 3: expected …`.
            let (line, why) = e
                .strip_prefix("line ")
                .and_then(|r| r.split_once(": "))
                .and_then(|(n, why)| Some((n.parse().ok()?, why)))
                .unwrap_or((1, e.as_str()));
            problems.at(file, line, 1, "Read", why.to_string());
            return Ok(None);
        }
    };
    let bnf = grammar::bnf(&g);
    let found: Vec<qed_model::ir::Diagnostic> = tools
        .ask(Question::Grammar, &canonical_text(&bnf)?)?
        .unwrap_or_default();
    for d in &found {
        problems.gate(file, (places::of_rule(text, &d.element), 1), d);
    }
    if !found.iter().any(|d| d.severity == Severity::Error) {
        for r in &grammar::analyse(&bnf).useless {
            problems.own(
                file,
                places::of_rule(text, r),
                1,
                format!("the rule {r} derives no text"),
            );
        }
    }
    for f in grammar::mapping::check(&g, model) {
        let (line, why) = (
            places::of_rule(text, &f.rule),
            format!("{}: {}", f.rule, f.message),
        );
        match f.error {
            true => problems.own(file, line, 1, why),
            false if first => problems.warn(file, line, 1, why),
            false => {}
        }
    }
    Ok(Some(g))
}

/// Problems of the contract that say `what` of the profile's file, for
/// what has no other place.
pub fn as_problems(error: &Error) -> Vec<Value> {
    match error {
        Error::Refused { problems, .. } => problems.clone(),
        other => contract::normalised(json!([{"rule": "Read", "message": other.to_string()}])),
    }
}
