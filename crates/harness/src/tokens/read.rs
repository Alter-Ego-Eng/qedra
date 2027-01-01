//! Reading W3C Design Tokens Community Group (DTCG) files: groups, tokens,
//! inherited `$type`, aliases, themes, and the contrast pairs declared under
//! `$extensions` / `org.qedra.contrast`; values checked and written in a
//! canonical form.

use serde_json::Value;

use super::{Diagnostic, Severity};

/// The groups whose tokens belong to a theme: the group's name is the theme.
pub const THEME_GROUPS: [&str; 3] = ["light", "dark", "high-contrast"];

/// The key of the contrast pairs in a file's root `$extensions`.
pub const PAIRS_KEY: &str = "org.qedra.contrast";

/// One token as read, before aliases are resolved.
#[derive(Debug, Clone)]
pub struct Token {
    /// The groups and the name (`color`, `light`, `text`).
    pub path: Vec<String>,
    /// The path without the theme group (`color.text`).
    pub neutral: String,
    pub theme: Option<String>,
    /// The file it was read from (an index into the files).
    pub file: usize,
    /// The DTCG `$type`, its own or inherited from a group.
    pub kind: Option<String>,
    /// The path the value names, for an alias (`{color.brand}`).
    pub alias: Option<String>,
    pub value: Value,
    pub description: Option<String>,
}

impl Token {
    pub fn dotted(&self) -> String {
        self.path.join(".")
    }
}

/// A text and background pair whose contrast is checked.
#[derive(Debug, Clone)]
pub struct Pair {
    pub text: String,
    pub background: String,
    pub large: bool,
    /// The ratio asked for, in hundredths (450 for 4.5:1).
    pub minimum: u32,
    pub file: usize,
    /// Its position in the declaration, from 0.
    pub index: usize,
}

/// One file read: its tokens and pairs.
pub struct File {
    pub name: String,
    pub text: String,
    pub theme: Option<String>,
}

/// A colour in sRGB, 8 bits a channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub fn hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }
}

/// The DTCG types qed reads, with their value in `TokenType`.
pub const TYPES: [(&str, &str); 13] = [
    ("color", "Colour"),
    ("dimension", "Dimension"),
    ("fontFamily", "FontFamily"),
    ("fontWeight", "FontWeight"),
    ("duration", "Duration"),
    ("cubicBezier", "CubicBezier"),
    ("number", "Number"),
    ("strokeStyle", "StrokeStyle"),
    ("border", "Border"),
    ("transition", "Transition"),
    ("shadow", "Shadow"),
    ("gradient", "Gradient"),
    ("typography", "Typography"),
];

pub fn type_value(kind: &str) -> Option<&'static str> {
    TYPES.iter().find(|(k, _)| *k == kind).map(|(_, v)| *v)
}

/// The path an alias names: `{color.brand}` is `color.brand`.
pub fn alias_of(v: &Value) -> Option<String> {
    let s = v.as_str()?.trim();
    let inner = s.strip_prefix('{')?.strip_suffix('}')?;
    (!inner.is_empty() && !inner.contains(['{', '}'])).then(|| inner.trim().to_string())
}

/// Every alias written inside a composite value (`{color.border}` in a
/// border), in order.
pub fn aliases_within(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(_) => out.extend(alias_of(v)),
        Value::Array(items) => items.iter().for_each(|i| aliases_within(i, out)),
        Value::Object(m) => m.values().for_each(|i| aliases_within(i, out)),
        _ => {}
    }
}

/// The line and column (from 1) where a token's name is written in the file:
/// each name of its path searched as a key after the previous one.
pub fn locate(text: &str, path: &[String]) -> (u32, u32) {
    let mut at = 0;
    for name in path {
        let key = format!("\"{name}\"");
        let mut from = at;
        let found = loop {
            let Some(i) = text[from..].find(&key) else {
                break None;
            };
            let end = from + i + key.len();
            if text[end..].trim_start().starts_with(':') {
                break Some(from + i);
            }
            from = end;
        };
        match found {
            Some(i) => at = i,
            None => break,
        }
    }
    let line = text[..at].matches('\n').count() as u32 + 1;
    let column = (at - text[..at].rfind('\n').map_or(0, |i| i + 1)) as u32 + 1;
    (line, column)
}

/// Read one file's tokens and pairs.
pub fn read(
    index: usize,
    file: &File,
    tokens: &mut Vec<Token>,
    pairs: &mut Vec<Pair>,
    diags: &mut Vec<Diagnostic>,
) -> Result<(), String> {
    let root: Value =
        serde_json::from_str(&file.text).map_err(|e| format!("{}: {e}", file.name))?;
    if !root.is_object() {
        return Err(format!("{}: a DTCG file is a JSON object", file.name));
    }
    let mut walker = Walker {
        index,
        file,
        tokens,
        diags,
    };
    walker.group(&root, &mut Vec::new(), None, file.theme.clone());
    read_pairs(index, file, &root, pairs, walker.diags);
    Ok(())
}

struct Walker<'a> {
    index: usize,
    file: &'a File,
    tokens: &'a mut Vec<Token>,
    diags: &'a mut Vec<Diagnostic>,
}

impl Walker<'_> {
    fn diag(
        &mut self,
        rule: &'static str,
        severity: Severity,
        path: &[String],
        msg: String,
        hint: String,
    ) {
        let (line, column) = locate(&self.file.text, path);
        self.diags.push(Diagnostic {
            rule,
            severity,
            element: path.join("."),
            message: msg,
            hint,
            file: self.file.name.clone(),
            line,
            column,
        });
    }

    fn group(
        &mut self,
        node: &Value,
        path: &mut Vec<String>,
        kind: Option<String>,
        theme: Option<String>,
    ) {
        let Some(map) = node.as_object() else {
            self.diag(
                "DT.Value",
                Severity::Error,
                path,
                "neither a group nor a token".into(),
                "write a group (an object of tokens) or a token (an object with `$value`)".into(),
            );
            return;
        };
        let kind = match map.get("$type") {
            Some(Value::String(t)) => Some(t.clone()),
            _ => kind,
        };
        if map.contains_key("$value") {
            self.token(map, path, kind, theme);
            return;
        }
        for (name, child) in map {
            if name.starts_with('$') {
                continue;
            }
            path.push(name.clone());
            if name.contains(['.', '{', '}']) {
                self.diag(
                    "DT.Name",
                    Severity::Warning,
                    path,
                    format!("the name \"{name}\" has a character DTCG does not allow in names (`.`, `{{` or `}}`): aliases cannot name it unambiguously"),
                    format!("rename it, for example \"{}\"", name.replace(['.', '{', '}'], "-")),
                );
            }
            let theme = match &theme {
                None if THEME_GROUPS.contains(&name.as_str()) => Some(name.clone()),
                t => t.clone(),
            };
            self.group(child, path, kind.clone(), theme);
            path.pop();
        }
    }

    fn token(
        &mut self,
        map: &serde_json::Map<String, Value>,
        path: &[String],
        kind: Option<String>,
        theme: Option<String>,
    ) {
        let value = map["$value"].clone();
        let neutral: Vec<&str> = path
            .iter()
            .filter(|p| Some(p.as_str()) != theme.as_deref() || self.file.theme.is_some())
            .map(String::as_str)
            .collect();
        if let Some(k) = &kind
            && type_value(k).is_none()
        {
            self.diag(
                "DT.Type",
                Severity::Error,
                path,
                format!("the type \"{k}\" is not a DTCG type"),
                format!(
                    "use one of {}",
                    TYPES.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ")
                ),
            );
        }
        self.tokens.push(Token {
            path: path.to_vec(),
            neutral: neutral.join("."),
            theme,
            file: self.index,
            kind,
            alias: alias_of(&value),
            value,
            description: map
                .get("$description")
                .and_then(Value::as_str)
                .map(str::to_string),
        });
    }
}

/// The pairs of `$extensions` / `org.qedra.contrast`: a list of objects with
/// `text`, `background`, and optionally `large` and `minimum`.
fn read_pairs(
    index: usize,
    file: &File,
    root: &Value,
    pairs: &mut Vec<Pair>,
    diags: &mut Vec<Diagnostic>,
) {
    let Some(list) = root.get("$extensions").and_then(|e| e.get(PAIRS_KEY)) else {
        return;
    };
    let at = vec!["$extensions".to_string(), PAIRS_KEY.to_string()];
    let (line, column) = locate(&file.text, &at);
    let mut bad = |i: Option<usize>, msg: String, hint: &str| {
        diags.push(Diagnostic {
            rule: "DT.Pair",
            severity: Severity::Error,
            element: match i {
                Some(i) => format!("{PAIRS_KEY}[{i}]"),
                None => PAIRS_KEY.into(),
            },
            message: msg,
            hint: hint.into(),
            file: file.name.clone(),
            line,
            column,
        });
    };
    let Some(list) = list.as_array() else {
        bad(
            None,
            "the contrast pairs are not a list".into(),
            "write a list of {\"text\": \"{…}\", \"background\": \"{…}\"}",
        );
        return;
    };
    for (i, p) in list.iter().enumerate() {
        let name = |key: &str| {
            p.get(key)
                .and_then(|v| alias_of(v).or_else(|| v.as_str().map(str::to_string)))
        };
        let (Some(text), Some(background)) = (name("text"), name("background")) else {
            bad(
                Some(i),
                "a pair needs a `text` and a `background` token".into(),
                "write both, as aliases: \"text\": \"{color.text}\"",
            );
            continue;
        };
        let large = p.get("large").and_then(Value::as_bool).unwrap_or(false);
        let least = if large { 300 } else { 450 };
        let minimum = match p.get("minimum").map(Value::as_f64) {
            None => least,
            Some(Some(m)) if (1.0..=21.0).contains(&m) => (m * 100.0).round() as u32,
            Some(_) => {
                bad(
                    Some(i),
                    "the minimum is not a ratio from 1 to 21".into(),
                    "write it as a number, 7 for 7:1",
                );
                continue;
            }
        };
        if minimum < least {
            bad(
                Some(i),
                format!(
                    "the minimum {}:1 is below WCAG 2.2's {}:1 for {} text",
                    ratio(minimum),
                    ratio(least),
                    if large { "large" } else { "normal" }
                ),
                "remove the minimum, or ask for more (7 is level AAA)",
            );
            continue;
        }
        pairs.push(Pair {
            text,
            background,
            large,
            minimum,
            file: index,
            index: i,
        });
    }
}

/// A ratio in hundredths, as people write it (`4.5`, `21`).
pub fn ratio(hundredths: u32) -> String {
    let s = format!("{}.{:02}", hundredths / 100, hundredths % 100);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A colour value: a hex string (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`),
/// or a DTCG object in the `srgb` colour space (or with its `hex`).
pub fn colour(v: &Value) -> Result<Rgba, String> {
    match v {
        Value::String(s) => hex(s),
        Value::Object(m) => {
            let space = m.get("colorSpace").and_then(Value::as_str).unwrap_or("");
            let alpha = match m.get("alpha") {
                None => 1.0,
                Some(a) => a
                    .as_f64()
                    .filter(|a| (0.0..=1.0).contains(a))
                    .ok_or("the alpha is not a number from 0 to 1")?,
            };
            let a = (alpha * 255.0).round() as u8;
            if space == "srgb" {
                let c = m
                    .get("components")
                    .and_then(Value::as_array)
                    .ok_or("an srgb colour has three components")?;
                let ch: Vec<f64> = c
                    .iter()
                    .filter_map(Value::as_f64)
                    .filter(|x| (0.0..=1.0).contains(x))
                    .collect();
                if c.len() != 3 || ch.len() != 3 {
                    return Err("an srgb colour has three components, each from 0 to 1".into());
                }
                let q = |x: f64| (x * 255.0).round() as u8;
                return Ok(Rgba {
                    r: q(ch[0]),
                    g: q(ch[1]),
                    b: q(ch[2]),
                    a,
                });
            }
            match m.get("hex").and_then(Value::as_str) {
                Some(h) => hex(h).map(|c| Rgba { a, ..c }),
                None if space.is_empty() => {
                    Err("a colour object needs `colorSpace` and `components`".into())
                }
                None => Err(format!(
                    "the colour space \"{space}\" is read only with its `hex` fallback"
                )),
            }
        }
        _ => Err("a colour is a string or an object".into()),
    }
}

fn hex(s: &str) -> Result<Rgba, String> {
    let digits = s
        .strip_prefix('#')
        .ok_or_else(|| format!("\"{s}\" is not a colour (#rrggbb)"))?;
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "\"{s}\" has characters that are not hexadecimal digits"
        ));
    }
    let n: Vec<u8> = digits
        .chars()
        .map(|c| c.to_digit(16).unwrap_or(0) as u8)
        .collect();
    let (r, g, b, a) = match n.len() {
        3 => (n[0] * 17, n[1] * 17, n[2] * 17, 255),
        4 => (n[0] * 17, n[1] * 17, n[2] * 17, n[3] * 17),
        6 => (n[0] * 16 + n[1], n[2] * 16 + n[3], n[4] * 16 + n[5], 255),
        8 => (
            n[0] * 16 + n[1],
            n[2] * 16 + n[3],
            n[4] * 16 + n[5],
            n[6] * 16 + n[7],
        ),
        _ => {
            return Err(format!(
                "\"{s}\" has {} digits; a colour has 3, 4, 6 or 8",
                n.len()
            ));
        }
    };
    Ok(Rgba { r, g, b, a })
}

/// A number and unit, as an object (`{"value": 16, "unit": "px"}`) or a
/// string (`16px`), with one of the units given.
fn measure(v: &Value, units: &[&str]) -> Result<String, String> {
    let (n, unit) = match v {
        Value::Object(m) => {
            let n = m
                .get("value")
                .and_then(Value::as_f64)
                .ok_or("the value is not a number")?;
            let u = m
                .get("unit")
                .and_then(Value::as_str)
                .ok_or("the unit is missing")?;
            (n, u.to_string())
        }
        Value::String(s) => {
            let i = s
                .find(|c: char| c.is_ascii_alphabetic())
                .ok_or("the unit is missing")?;
            let n: f64 = s[..i]
                .trim()
                .parse()
                .map_err(|_| format!("\"{s}\" does not start with a number"))?;
            (n, s[i..].trim().to_string())
        }
        Value::Number(n) if *n == serde_json::Number::from(0) => (0.0, units[0].to_string()),
        _ => return Err("it is no number with a unit, such as \"16px\"".into()),
    };
    if !units.contains(&unit.as_str()) {
        return Err(format!(
            "the unit \"{unit}\" is not one of {}",
            units.join(", ")
        ));
    }
    Ok(format!("{}{unit}", number(n)))
}

fn number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// The value of a token that is not an alias, checked against its type and
/// written canonically; for a colour, its channels too.
pub fn value(kind: &str, v: &Value) -> Result<(String, Option<Rgba>), String> {
    let compact = || serde_json::to_string(v).unwrap_or_default();
    Ok(match kind {
        "color" => {
            let c = colour(v)?;
            (c.hex(), Some(c))
        }
        "dimension" => (measure(v, &["px", "rem"])?, None),
        "duration" => (measure(v, &["ms", "s"])?, None),
        "number" => (
            v.as_f64()
                .map(number)
                .ok_or("it is written otherwise than as a number")?,
            None,
        ),
        "fontFamily" => match v {
            Value::String(s) => (s.clone(), None),
            Value::Array(a) if !a.is_empty() && a.iter().all(Value::is_string) => {
                let names: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
                (names.join(", "), None)
            }
            _ => return Err("a font family is a name or a list of names".into()),
        },
        "fontWeight" => match v {
            Value::Number(n) if n.as_f64().is_some_and(|w| (1.0..=1000.0).contains(&w)) => {
                (n.to_string(), None)
            }
            Value::String(s) => (s.clone(), None),
            _ => return Err("a font weight is a number from 1 to 1000 or a name".into()),
        },
        "cubicBezier" => match v.as_array() {
            Some(a) if a.len() == 4 && a.iter().all(Value::is_number) => {
                // The first and the third are times, of the whole as 1.
                let time = |n: usize| a[n].as_f64().is_some_and(|x| (0.0..=1.0).contains(&x));
                if !time(0) || !time(2) {
                    return Err("the first and the third number of a curve are from 0 to 1".into());
                }
                (compact(), None)
            }
            _ => return Err("a cubic Bézier curve is four numbers".into()),
        },
        _ => (compact(), None),
    })
}
