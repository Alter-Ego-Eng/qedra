//! `src/tokens.css`: the design tokens the page is drawn with, as custom
//! properties of CSS, light and dark. They come from a model of design tokens
//! (`qed lift --tokens`, docs/guide/design-tokens.md) that the application
//! uses, or from ours. The gate has checked the contrast of each pair of the
//! model; what is checked here is that every pair the page draws is one.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use qed_cartridge_api::CartridgeError;
use qed_model::instances::Datum;
use qed_model::ir::{Instance, Model};
use qed_model::tuml;

use crate::unsupported;

/// What the page's style reads that is no colour.
const SIZES: &[&str] = &[
    "space.small",
    "space.medium",
    "space.large",
    "size.text",
    "size.heading",
    "size.title",
    "radius.control",
    "radius.card",
    "font.body",
];

const COLOURS: &[&str] = &[
    "ink",
    "paper",
    "card",
    "line",
    "edge",
    "quiet",
    "accent",
    "on-accent",
    "focus",
    "wrong",
];

/// The pairs the page draws, each a colour on its background: text, then what
/// is no text (WCAG 2.2, 1.4.3 and 1.4.11).
const PAIRS: &[(&str, &str)] = &[
    ("ink", "paper"),
    ("ink", "card"),
    ("quiet", "paper"),
    ("quiet", "card"),
    ("accent", "paper"),
    ("accent", "card"),
    ("on-accent", "accent"),
    ("wrong", "paper"),
    ("wrong", "card"),
    ("edge", "paper"),
    ("focus", "paper"),
    ("focus", "card"),
];

const THEMES: &[&str] = &["light", "dark"];

fn slot<'i>(i: &'i Instance, name: &str) -> Option<&'i Datum> {
    let named = |id: &str| id.rsplit('.').next() == Some(name);
    i.slots
        .iter()
        .find(|s| named(&s.feature))
        .map(|s| &s.value)
}

fn text<'i>(i: &'i Instance, name: &str) -> Option<&'i str> {
    match slot(i, name)? {
        Datum::TextDatum { value } => Some(value),
        Datum::LiteralDatum { literal } => literal.rsplit('.').next(),
        Datum::ObjectDatum { instance } => Some(instance),
        _ => None,
    }
}

struct Tokens<'m> {
    by_name: BTreeMap<&'m str, &'m Instance>,
    /// Each token's path.
    by_path: BTreeMap<&'m str, &'m Instance>,
    pairs: BTreeSet<(&'m str, &'m str)>,
}

fn read(model: &Model) -> Tokens<'_> {
    let of = |class: &'static str| model.instances.iter().filter(move |i| i.class == class);
    let by_name: BTreeMap<_, _> = of("Token").map(|i| (i.name.as_str(), i)).collect();
    let path = |name: Option<&str>| text(by_name.get(name?)?, "path");
    Tokens {
        pairs: of("ContrastPair")
            .filter_map(|p| Some((path(text(p, "foreground"))?, path(text(p, "background"))?)))
            .collect(),
        by_path: (by_name.values())
            .filter_map(|i| Some((text(i, "path")?, *i)))
            .collect(),
        by_name,
    }
}

impl Tokens<'_> {
    /// The value of a token, through the tokens it stands for, as CSS writes
    /// it; none when there is no such token.
    fn css(&self, path: &str) -> Result<Option<String>, CartridgeError> {
        let Some(mut token) = self.by_path.get(path).copied() else {
            return Ok(None);
        };
        // The lift refuses a cycle, and a chain is no longer than the tokens.
        for _ in 0..self.by_path.len() {
            match text(token, "target").and_then(|t| self.by_name.get(t)) {
                Some(next) => token = next,
                None => break,
            }
        }
        let value = text(token, "value").unwrap_or_default();
        let written = match text(token, "kind") {
            Some("Colour") => colour(value),
            Some("Dimension") => dimension(value),
            Some("FontFamily") => fonts(value),
            _ => None,
        };
        written.map(Some).ok_or_else(|| {
            unsupported(
                &token.name,
                format!("the page cannot draw `{path}` with `{value}`: it needs a colour, a length or names of fonts"),
            )
        })
    }
}

fn colour(value: &str) -> Option<String> {
    let digits = value.strip_prefix('#')?;
    let good = matches!(digits.len(), 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit());
    good.then(|| value.to_string())
}

fn dimension(value: &str) -> Option<String> {
    let number = (value.strip_suffix("rem")).or_else(|| value.strip_suffix("px"))?;
    let good = !number.is_empty()
        && number.chars().all(|c| c.is_ascii_digit() || c == '.')
        && number.parse::<f64>().is_ok();
    good.then(|| value.to_string())
}

/// Names of fonts, each in quotes but the generic ones.
fn fonts(value: &str) -> Option<String> {
    const GENERIC: &[&str] = &["system-ui", "sans-serif", "serif", "monospace"];
    let names: Vec<String> = value
        .split(',')
        .map(str::trim)
        .map(|name| {
            let plain = |c: char| c.is_alphanumeric() || " -_".contains(c);
            match GENERIC.contains(&name) {
                true => Some(name.to_string()),
                false => {
                    (!name.is_empty() && name.chars().all(plain)).then(|| format!("\"{name}\""))
                }
            }
        })
        .collect::<Option<_>>()?;
    (!names.is_empty()).then(|| names.join(", "))
}

/// Our own, for an application that uses no model of tokens.
fn ours() -> &'static Model {
    static OURS: LazyLock<Model> = LazyLock::new(|| {
        let read = |text: &str, used: &[Model]| {
            tuml::parse_with(text, used).unwrap_or_else(|e| panic!("the tokens of web-app: {e}"))
        };
        let design = read(
            include_str!("../../../../model/fixtures/design.tuml"),
            &[],
        );
        read(
            include_str!("../../../../model/fixtures/application/page-tokens.tuml"),
            &[design],
        )
    });
    &OURS
}

pub fn css(model: &Model) -> Result<String, CartridgeError> {
    let (theirs, ours) = (read(model), read(ours()));
    // The colours are of one palette: all of the model, or all of ours.
    let coloured = THEMES.iter().any(|t| {
        let named = |c: &&str| theirs.by_path.contains_key(format!("color.{t}.{c}").as_str());
        COLOURS.iter().any(|c| named(&c))
    });
    let palette = if coloured { &theirs } else { &ours };
    let mut lacking = Vec::new();
    for theme in THEMES {
        for (front, back) in PAIRS {
            let path = |c: &str| format!("color.{theme}.{c}");
            if !(palette.pairs.iter()).any(|(f, b)| *f == path(front) && *b == path(back)) {
                lacking.push(format!("{} on {}", path(front), path(back)));
            }
        }
    }
    if !lacking.is_empty() {
        return Err(unsupported(
            &model.name,
            format!(
                "the page draws pairs of colours whose contrast its tokens do not declare, so nothing has checked them: {}; declare them in the token file (docs/guide/design-tokens.md) and lift it again",
                lacking.join(", ")
            ),
        ));
    }
    let mut themed: BTreeMap<&str, Vec<(String, String)>> = BTreeMap::new();
    for theme in THEMES {
        for c in COLOURS {
            let path = format!("color.{theme}.{c}");
            let value = palette.css(&path)?.ok_or_else(|| {
                unsupported(
                    &model.name,
                    format!("its tokens have no `{path}`, which the page draws with"),
                )
            })?;
            let line = (format!("--color-{c}"), value);
            themed.entry(theme).or_default().push(line);
        }
    }
    let mut plain = Vec::new();
    for path in SIZES {
        let value = match theirs.css(path)? {
            Some(value) => value,
            None => ours.css(path)?.expect("ours has every size"),
        };
        plain.push((format!("--{}", path.replace('.', "-")), value));
    }
    let lines = |all: &[(String, String)], pad: &str| -> String {
        all.iter()
            .map(|(name, value)| format!("{pad}{name}: {value};\n"))
            .collect()
    };
    Ok(format!(
        "/* The design tokens of the page. Generated by qed (cartridge `web-app`) from\n   the model; do not edit. */\n\n:root {{\n{}{}}}\n\n@media (prefers-color-scheme: dark) {{\n  :root {{\n{}  }}\n}}\n",
        lines(&themed["light"], "  "),
        lines(&plain, "  "),
        lines(&themed["dark"], "    "),
    ))
}
