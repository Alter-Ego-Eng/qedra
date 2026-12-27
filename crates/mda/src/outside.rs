//! Cartridges written in qed and kept outside it, as a profile names them
//! (`[outside.NAME]`, step 50): which transformations run on which inputs,
//! and which grammars print what they make. Paths are relative to the
//! profile's directory and never leave it.

use std::collections::{BTreeMap, BTreeSet};

use qed_model::profile as m;
use qed_model::tuml::names::camel;
use serde::Deserialize;

/// A cartridge of a profile (`[outside.NAME]`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outside {
    /// The models of what its transformations read and make, by path.
    #[serde(default)]
    pub metamodels: Vec<String>,
    /// One of qed's target models by its name, or the path of its own.
    pub target: Option<String>,
    /// Its own settings (`[outside.NAME.settings]`).
    pub settings: Option<toml::Table>,
    /// The marks of the model's values it keeps the promises of.
    #[serde(default)]
    pub protects: Vec<Mark>,
    /// The data files it reads (`[[outside.NAME.data]]`).
    #[serde(default)]
    pub data: Vec<Data>,
    /// Its transformations, in the order they run.
    #[serde(default)]
    pub steps: Vec<Step>,
    /// The files it prints.
    #[serde(default)]
    pub files: Vec<Printed>,
    /// Texts copied as they are: the output's path, then the file's.
    #[serde(default)]
    pub copy: BTreeMap<String, String>,
}

/// A mark of a value (`, personal data`, `, secret`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mark {
    Personal,
    Secret,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    pub name: String,
    pub file: String,
    pub grammar: Option<String>,
    pub metamodel: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub name: String,
    pub transformation: String,
    /// The label of the mapping it starts from.
    pub entry: Option<String>,
    pub inputs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Printed {
    pub path: String,
    /// The step that makes what is printed; by default the last.
    pub of: Option<String>,
    /// The list whose elements are printed, a file for each.
    pub each: Option<String>,
    pub grammar: String,
    pub rule: Option<String>,
}

/// The inputs qed gives a transformation, each with the metamodel it is an
/// instance of; `settings` are of a metamodel of the cartridge's own.
pub const INPUTS: [(&str, Option<&str>); 6] = [
    ("model", Some("Qed")),
    ("bounded", Some("Bounded")),
    ("procedures", Some("Procedure")),
    ("profile", Some("Profile")),
    ("target", Some("Target")),
    ("settings", None),
];

/// Whether `path` is a relative path that stays where it starts: `/`
/// between its parts, none of them empty, `.` or `..`, and nothing a system
/// reads otherwise (`\`, a drive's `:`).
pub fn is_inside(path: &str) -> bool {
    !path.is_empty()
        && !path.contains(['\\', ':', '\0'])
        && path
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

impl Outside {
    /// What is wrong with the settings themselves, before any file is read.
    pub(crate) fn check(&self, name: &str) -> Result<(), String> {
        let fail = |what: String| Err(format!("outside cartridge `{name}`: {what}"));
        let target = self.target.iter().filter(|t| t.ends_with(".tuml"));
        let paths = self
            .metamodels
            .iter()
            .chain(target)
            .chain(self.data.iter().map(|d| &d.file))
            .chain(self.data.iter().filter_map(|d| d.grammar.as_ref()))
            .chain(self.steps.iter().map(|s| &s.transformation))
            .chain(self.files.iter().map(|f| &f.grammar))
            .chain(self.copy.values());
        for path in paths {
            if !is_inside(path) {
                return fail(format!(
                    "the path {path:?} may leave the directory of the profile: write it relative to that directory, without `..`"
                ));
            }
        }
        for path in self.copy.keys().chain(self.files.iter().map(|f| &f.path)) {
            if !is_inside(path) {
                return fail(format!(
                    "the path {path:?} is not a relative path within the output"
                ));
            }
        }
        if self.files.is_empty() && self.copy.is_empty() {
            return fail(format!(
                "it writes no file: say which with [[outside.{name}.files]]"
            ));
        }
        let mut known: BTreeSet<&str> = INPUTS.iter().map(|i| i.0).collect();
        for d in &self.data {
            if !known.insert(&d.name) {
                return fail(format!("two inputs are called `{}`", d.name));
            }
        }
        for s in &self.steps {
            for i in &s.inputs {
                if !known.contains(i.as_str()) {
                    return fail(format!(
                        "step `{}` reads `{i}`, which is no input: write one of {}",
                        s.name,
                        known
                            .iter()
                            .map(|k| format!("`{k}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                if i == "settings" && self.settings.is_none() {
                    return fail(format!(
                        "step `{}` reads `settings`: write them under [outside.{name}.settings]",
                        s.name
                    ));
                }
                if ["bounded", "procedures", "target"].contains(&i.as_str())
                    && self.target.is_none()
                {
                    return fail(format!(
                        "step `{}` reads `{i}`, which follows a target model: add `target`",
                        s.name
                    ));
                }
            }
            if !known.insert(&s.name) {
                return fail(format!("two inputs are called `{}`", s.name));
            }
        }
        for f in &self.files {
            match &f.of {
                Some(of) if !self.steps.iter().any(|s| s.name == *of) => {
                    return fail(format!(
                        "the file {:?} is of `{of}`, which is no step",
                        f.path
                    ));
                }
                None if self.steps.is_empty() => {
                    return fail(format!(
                        "the file {:?} prints what a step makes, and there is none",
                        f.path
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// The step that makes what `file` prints.
    pub fn step_of<'a>(&'a self, file: &'a Printed) -> &'a str {
        match (&file.of, self.steps.last()) {
            (Some(of), _) => of,
            (None, Some(last)) => &last.name,
            (None, None) => "",
        }
    }

    /// Its settings as JSON, each name as a model holds it (`tray_width` and
    /// `tray-width` are `trayWidth`).
    pub fn settings_json(&self) -> Option<serde_json::Value> {
        self.settings.as_ref().map(table)
    }

    pub(crate) fn to_model(&self, name: &str) -> m::OutsideSettings {
        m::OutsideSettings {
            name: name.to_string(),
            metamodels: self.metamodels.clone(),
            target: self.target.clone(),
            settings: self.settings_json().map(|v| v.to_string()),
            protects: self
                .protects
                .iter()
                .map(|p| match p {
                    Mark::Personal => m::Mark::Personal,
                    Mark::Secret => m::Mark::Secret,
                })
                .collect(),
            data: self
                .data
                .iter()
                .map(|d| m::DataSettings {
                    name: d.name.clone(),
                    file: d.file.clone(),
                    grammar: d.grammar.clone(),
                    metamodel: d.metamodel.clone(),
                })
                .collect(),
            steps: self
                .steps
                .iter()
                .map(|s| m::StepSettings {
                    name: s.name.clone(),
                    transformation: s.transformation.clone(),
                    entry: s.entry.clone(),
                    inputs: s.inputs.clone(),
                })
                .collect(),
            files: self
                .files
                .iter()
                .map(|f| m::PrintedSettings {
                    path: f.path.clone(),
                    of: self.step_of(f).to_string(),
                    each: f.each.clone(),
                    grammar: f.grammar.clone(),
                    rule: f.rule.clone(),
                })
                .collect(),
            copies: self
                .copy
                .iter()
                .map(|(path, file)| m::CopySettings {
                    path: path.clone(),
                    file: file.clone(),
                })
                .collect(),
        }
    }
}

fn table(t: &toml::Table) -> serde_json::Value {
    fn name(key: &str) -> String {
        let words: Vec<String> = key
            .split(['_', '-', ' '])
            .filter(|w| !w.is_empty())
            .map(String::from)
            .collect();
        camel(&words)
    }
    fn value(v: &toml::Value) -> serde_json::Value {
        match v {
            toml::Value::String(s) => s.clone().into(),
            toml::Value::Integer(n) => (*n).into(),
            // A decimal is a text, exact, as qed's data holds it.
            toml::Value::Float(x) => x.to_string().into(),
            toml::Value::Boolean(b) => (*b).into(),
            toml::Value::Datetime(d) => d.to_string().into(),
            toml::Value::Array(a) => a.iter().map(value).collect(),
            toml::Value::Table(t) => table(t),
        }
    }
    t.iter().map(|(k, v)| (name(k), value(v))).collect()
}

#[cfg(test)]
mod tests {
    use crate::Profile;

    fn profile(outside: &str) -> Result<Profile, String> {
        Profile::parse(&format!(
            "name = \"p\"\ncartridges = [\"kit\"]\n[outside.kit]\n{outside}"
        ))
    }

    #[test]
    fn a_cartridge_is_read_with_its_settings() {
        let p = profile(
            "metamodels = [\"kit.tuml\"]\n\
             [outside.kit.settings]\ntray_width = 3\nratio = 0.5\n\
             [[outside.kit.steps]]\nname = \"made\"\ntransformation = \"t.tuml\"\ninputs = [\"model\", \"settings\"]\n\
             [[outside.kit.files]]\npath = \"{model}.txt\"\ngrammar = \"g.ebnf\"\n",
        )
        .unwrap();
        let k = &p.to_model().outside[0];
        assert_eq!(
            k.settings.as_deref(),
            Some(r#"{"ratio":"0.5","trayWidth":3}"#)
        );
        assert_eq!(k.files[0].of, "made");
    }

    #[test]
    fn what_cannot_work_is_refused_before_any_file_is_read() {
        let refused = |text: &str, said: &str| {
            let e = profile(text).unwrap_err();
            assert!(e.contains(said), "{e}");
        };
        refused("metamodels = [\"../kit.tuml\"]", "may leave the directory");
        refused("metamodels = [\"/etc/passwd\"]", "may leave the directory");
        refused("", "writes no file");
        refused("copy = { \"../a\" = \"a\" }", "within the output");
        refused(
            "[[outside.kit.steps]]\nname = \"s\"\ntransformation = \"t.tuml\"\ninputs = [\"modle\"]\n\
             [[outside.kit.files]]\npath = \"a\"\ngrammar = \"g\"",
            "`modle`, which is no input",
        );
        refused(
            "[[outside.kit.steps]]\nname = \"s\"\ntransformation = \"t.tuml\"\ninputs = [\"bounded\"]\n\
             [[outside.kit.files]]\npath = \"a\"\ngrammar = \"g\"",
            "add `target`",
        );
        let e = Profile::parse("name = \"p\"\ncartridges = []\n[outside.kit]\ncopy = {a = \"a\"}")
            .unwrap_err();
        assert!(e.contains("not among the cartridges"), "{e}");
    }
}
