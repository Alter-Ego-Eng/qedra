//! `qed lift --tokens FILE.json...` (roadmap step 51): design tokens in the
//! W3C Design Tokens Community Group (DTCG) format lifted into a model of
//! instances of the design classes (`model/fixtures/design.tuml`), with the
//! checks a reviewer can trust: aliases resolve, no cycle among them, colours
//! are valid, and declared text and background pairs reach the WCAG 2.2
//! contrast ratio. See `docs/guide/design-tokens.md`.

mod check;
mod read;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use qed_model::tuml;
use serde_json::json;

use crate::Result;
use check::Context;
use qed_core::report::Format;
use read::File;

/// The class model the lifted instances use. It moves to
/// `model/self/design.tuml` through a recorded patch session.
pub const DESIGN: &str = include_str!("../../../../model/fixtures/design.tuml");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

/// A problem of the tokens: the token's path, the rule, and a fix.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Diagnostic {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub rule: &'static str,
    pub severity: Severity,
    pub element: String,
    pub message: String,
    pub hint: String,
}

/// What a lift gives: the model (unless a problem prevents writing it) and
/// every problem found.
pub struct Lifted {
    pub model: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Lift the files: each `(name, text, theme)`; a file's theme applies to
/// all its tokens.
pub fn lift(name: &str, files: Vec<File>) -> Result<Lifted> {
    let mut tokens = Vec::new();
    let mut pairs = Vec::new();
    let mut diags = Vec::new();
    for (i, f) in files.iter().enumerate() {
        read::read(i, f, &mut tokens, &mut pairs, &mut diags)?;
    }
    let checked = Context {
        files: &files,
        tokens: &tokens,
        diags: &mut diags,
    }
    .check(&pairs);
    diags.sort();
    diags.dedup();
    // A contrast failure can be written (the gate rejects it again, rule
    // "text is readable on its background"); other errors cannot.
    let writable = !diags
        .iter()
        .any(|d| d.severity == Severity::Error && d.rule != "DT.Contrast");
    let model = if writable {
        let origin: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        let text = write(name, &origin.join(", "), &tokens, &pairs, &checked);
        let design = tuml::parse(DESIGN).map_err(|e| format!("design.tuml: {e}"))?;
        let model = tuml::parse_with(&text, &[design])
            .map_err(|e| format!("the lifted model does not read back: {e}\n{text}"))?;
        Some(tuml::print(&model).map_err(|e| e.to_string())?)
    } else {
        None
    };
    Ok(Lifted {
        model,
        diagnostics: diags,
    })
}

/// An instance name from words: `color.light.text-muted` is
/// `ColorLightTextMuted`.
fn camel(s: &str) -> String {
    let mut out = String::new();
    for part in s.split(|c: char| !c.is_ascii_alphanumeric()) {
        let mut cs = part.chars();
        if let Some(c) = cs.next() {
            out.push(c.to_ascii_uppercase());
            out.extend(cs);
        }
    }
    if !out.starts_with(|c: char| c.is_ascii_uppercase()) {
        out.insert(0, 'T');
    }
    out
}

/// Names of the instances: unique, and never a name of the design classes.
struct Names(BTreeSet<String>);

impl Names {
    fn new() -> Names {
        let mut used = BTreeSet::new();
        for w in DESIGN.split(|c: char| !c.is_ascii_alphanumeric()) {
            if w.starts_with(|c: char| c.is_ascii_uppercase()) {
                used.insert(w.to_string());
            }
        }
        Names(used)
    }

    fn fresh(&mut self, base: String) -> String {
        let mut name = base.clone();
        let mut n = 2;
        while self.0.contains(&name) {
            name = format!("{base}{n}");
            n += 1;
        }
        self.0.insert(name.clone());
        name
    }
}

fn quote(s: &str) -> String {
    let s = s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", s.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// The model of instances, before it is printed canonically.
fn write(
    name: &str,
    origin: &str,
    tokens: &[read::Token],
    pairs: &[read::Pair],
    c: &check::Checked,
) -> String {
    let mut names = Names::new();
    names.0.insert(name.to_string());
    let mut themes: Vec<(String, String)> = Vec::new();
    for t in tokens.iter().filter_map(|t| t.theme.as_ref()) {
        if !themes.iter().any(|(n, _)| n == t) {
            themes.push((t.clone(), names.fresh(camel(t))));
        }
    }
    let theme_of = |t: &Option<String>| {
        t.as_ref()
            .and_then(|t| themes.iter().find(|(n, _)| n == t))
            .map(|(_, i)| i.clone())
    };
    let token_names: Vec<String> = tokens
        .iter()
        .map(|t| {
            let in_path = t.theme.as_ref().is_some_and(|th| t.path.contains(th));
            let prefix = t
                .theme
                .as_ref()
                .filter(|_| !in_path)
                .map_or("", String::as_str);
            names.fresh(camel(&format!("{prefix} {}", t.dotted())))
        })
        .collect();
    let mut out = format!(
        "Model {name}, version 1, uses Design.\n> Design tokens lifted by `qed lift --tokens` from {origin}.\n\n"
    );
    let system = names.fresh(format!("{name}System"));
    let _ = write!(
        out,
        "The DesignSystem {system} has:\n  - name: {}\n  - origin: {}\n",
        quote(name),
        quote(origin)
    );
    if !themes.is_empty() {
        let ids: Vec<String> = themes.iter().map(|(_, i)| i.clone()).collect();
        let _ = writeln!(out, "  - themes: {}", list(&ids));
    }
    for (theme, id) in &themes {
        let _ = write!(out, "\nThe Theme {id} has:\n  - name: {}\n", quote(theme));
    }
    for (i, t) in tokens.iter().enumerate() {
        let kind = c.kind[i]
            .as_deref()
            .and_then(read::type_value)
            .unwrap_or("Number");
        let _ = write!(
            out,
            "\nThe Token {} has:\n  - path: {}\n  - kind: {kind}\n",
            token_names[i],
            quote(&t.dotted())
        );
        if let Some((v, rgba)) = &c.value[i] {
            let _ = writeln!(out, "  - value: {}", quote(v));
            if let Some(rgba) = rgba {
                let _ = write!(
                    out,
                    "  - red: {}\n  - green: {}\n  - blue: {}\n",
                    rgba.r, rgba.g, rgba.b
                );
                if rgba.a != 255 {
                    let _ = writeln!(out, "  - alpha: {}", rgba.a);
                }
            }
        }
        if let Some(d) = &t.description {
            let _ = writeln!(out, "  - description: {}", quote(d));
        }
        if let Some(th) = theme_of(&t.theme) {
            let _ = writeln!(out, "  - theme: {th}");
        }
        if let Some(j) = c.target[i] {
            let _ = writeln!(out, "  - target: {}", token_names[j]);
        }
    }
    for p in &c.pairs {
        let decl = &pairs[p.pair];
        let what = format!(
            "{} {} on {}",
            p.theme.as_deref().unwrap_or(""),
            tokens[p.text].neutral,
            tokens[p.background].neutral
        );
        let _ = write!(
            out,
            "\nThe ContrastPair {} has:\n",
            names.fresh(camel(&what))
        );
        if decl.large {
            out += "  - large: true\n";
        }
        if decl.minimum != 450 {
            let _ = writeln!(out, "  - minimum: {}", decl.minimum);
        }
        let _ = write!(
            out,
            "  - ratio: {}\n  - foreground: {}\n  - background: {}\n",
            p.ratio, token_names[p.text], token_names[p.background]
        );
        if let Some(th) = theme_of(&p.theme) {
            let _ = writeln!(out, "  - shown in: {th}");
        }
    }
    out
}

fn report(diags: &[Diagnostic], format: Format) -> String {
    let errors = diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    if format == Format::Json {
        let items: Vec<_> = diags
            .iter()
            .map(|d| {
                json!({
                    "element": d.element, "rule": d.rule,
                    "severity": if d.severity == Severity::Error { "Error" } else { "Warning" },
                    "message": d.message, "hint": d.hint,
                    "location": {"file": d.file, "line": d.line, "column": d.column},
                })
            })
            .collect();
        return serde_json::to_string_pretty(&items).unwrap_or_default() + "\n";
    }
    let mut out = String::new();
    for d in diags {
        let level = if d.severity == Severity::Error {
            "error"
        } else {
            "warning"
        };
        let _ = write!(
            out,
            "{}:{}:{}: {level}[{}] {}: {}\n  hint: {}\n",
            d.file, d.line, d.column, d.rule, d.element, d.message, d.hint
        );
    }
    out += &match errors {
        0 => "qed: the design tokens pass the checks\n".to_string(),
        1 => "1 error\n".to_string(),
        n => format!("{n} errors\n"),
    };
    out
}

pub const USAGE: &str = "usage: qed lift --tokens FILE.json... [--theme NAME=FILE.json]... [--model NAME] [--out MODEL.tuml | --check] [--format text|json]";

/// `qed lift --tokens FILE.json... [--theme NAME=FILE]... [--model NAME]
/// [--out MODEL.tuml | --check] [--format text|json]`
pub fn run(args: &[&str]) -> Result<()> {
    let mut files = Vec::new();
    let (mut name, mut out, mut check, mut format) = (None, None, false, Format::Text);
    let mut it = args.iter();
    let read = |path: &str, theme: Option<String>| -> Result<File> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        Ok(File {
            name: path.to_string(),
            text,
            theme,
        })
    };
    while let Some(a) = it.next() {
        match *a {
            "--theme" => {
                let v = it.next().ok_or(USAGE)?;
                let (theme, path) = v.split_once('=').ok_or(USAGE)?;
                files.push(read(path, Some(theme.to_string()))?);
            }
            "--model" => name = Some(it.next().ok_or(USAGE)?.to_string()),
            "--out" => out = Some(*it.next().ok_or(USAGE)?),
            "--check" => check = true,
            "--format" => format = it.next().and_then(|f| Format::parse(f)).ok_or(USAGE)?,
            f if !f.starts_with("--") => files.push(read(f, None)?),
            _ => return Err(USAGE.into()),
        }
    }
    let Some(first) = files.first() else {
        return Err(USAGE.into());
    };
    let name = name.unwrap_or_else(|| {
        let stem = Path::new(&first.name)
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        camel(&stem)
    });
    let lifted = lift(&name, files)?;
    let text = report(&lifted.diagnostics, format);
    match (&lifted.model, out, check) {
        (Some(m), None, false) => {
            print!("{m}");
            eprint!("{text}");
        }
        (Some(m), Some(path), false) => {
            std::fs::write(path, m)?;
            let dir = Path::new(path).parent().unwrap_or(Path::new("."));
            let classes = dir.join("design.tuml");
            if !classes.exists() {
                std::fs::write(&classes, DESIGN)?;
                eprintln!(
                    "qed: wrote the design classes the model uses to {}",
                    classes.display()
                );
            }
            print!("{text}");
        }
        _ => print!("{text}"),
    }
    let errors = lifted
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    match errors {
        0 => Ok(()),
        n => Err(format!(
            "{n} problem{} in the design tokens",
            if n == 1 { "" } else { "s" }
        )
        .into()),
    }
}
