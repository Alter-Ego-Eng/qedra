//! The checks of design tokens: aliases resolve, no cycle among them, types
//! agree, values (colours above all) are valid, and the WCAG 2.2 contrast
//! ratio of each declared text and background pair, with a fix.
//!
//! These checks are decidable and belong in the Lean gate; they run here, in
//! Rust, until a token gate is written (`docs/guide/design-tokens.md`). The
//! gate already re-checks the verdict of every pair from the lifted model
//! (`I.Rule`, rule "text is readable on its background").

use super::read::{self, File, Pair, Rgba, Token};
use super::{Diagnostic, Severity};

/// What resolving a path found.
enum Found {
    One(usize),
    Missing,
    Ambiguous(Vec<usize>),
}

/// The token a path names, seen from a theme: a token of that path, then of
/// that path without its theme group (`{color.text}` in the dark theme is
/// `color.dark.text`); of the same theme first, then of no theme.
fn lookup(tokens: &[Token], path: &str, theme: Option<&str>) -> Found {
    // A token of another theme is named only by a path that names its theme
    // group (`{color.light.text}`), or from a token of no theme.
    let pick = |exact: bool| -> Found {
        let c: Vec<usize> = (0..tokens.len())
            .filter(|&i| {
                let t = &tokens[i];
                let p = if exact { t.dotted() } else { t.neutral.clone() };
                p == path
                    && (theme.is_none()
                        || t.theme.is_none()
                        || t.theme.as_deref() == theme
                        || (exact && t.dotted() != t.neutral))
            })
            .collect();
        let of = |t: Option<&str>| c.iter().copied().find(|&i| tokens[i].theme.as_deref() == t);
        match (of(theme), of(None)) {
            (Some(i), _) | (None, Some(i)) => Found::One(i),
            _ if c.len() == 1 => Found::One(c[0]),
            _ if c.is_empty() => Found::Missing,
            _ => Found::Ambiguous(c),
        }
    };
    match pick(true) {
        Found::Missing => pick(false),
        f => f,
    }
}

/// The tokens resolved and checked.
pub struct Checked {
    /// The token each alias names.
    pub target: Vec<Option<usize>>,
    /// The DTCG type of each token, its own or its target's.
    pub kind: Vec<Option<String>>,
    /// The canonical value of each token that is not an alias, and its colour.
    pub value: Vec<Option<(String, Option<Rgba>)>>,
    pub pairs: Vec<PairResult>,
}

/// One pair in one theme, with its ratio.
pub struct PairResult {
    pub pair: usize,
    pub theme: Option<String>,
    pub text: usize,
    pub background: usize,
    pub ratio: u32,
}

pub struct Context<'a> {
    pub files: &'a [File],
    pub tokens: &'a [Token],
    pub diags: &'a mut Vec<Diagnostic>,
}

impl Context<'_> {
    fn at(
        &mut self,
        i: usize,
        rule: &'static str,
        severity: Severity,
        message: String,
        hint: String,
    ) {
        let t = &self.tokens[i];
        let file = &self.files[t.file];
        let (line, column) = read::locate(&file.text, &t.path);
        self.diags.push(Diagnostic {
            rule,
            severity,
            element: t.dotted(),
            message,
            hint,
            file: file.name.clone(),
            line,
            column,
        });
    }

    fn at_pair(
        &mut self,
        p: &Pair,
        rule: &'static str,
        severity: Severity,
        message: String,
        hint: String,
    ) {
        let file = &self.files[p.file];
        let at = ["$extensions".to_string(), read::PAIRS_KEY.to_string()];
        let (line, column) = read::locate(&file.text, &at);
        self.diags.push(Diagnostic {
            rule,
            severity,
            element: format!("{}[{}]", read::PAIRS_KEY, p.index),
            message,
            hint,
            file: file.name.clone(),
            line,
            column,
        });
    }

    /// The hint for a path that names nothing: the nearest path, if one is near.
    /// The token `except` (the alias itself) is never suggested.
    fn nearest(&self, path: &str, except: Option<usize>) -> String {
        let best = (0..self.tokens.len())
            .filter(|&i| Some(i) != except)
            .flat_map(|i| [self.tokens[i].dotted(), self.tokens[i].neutral.clone()])
            .map(|p| (distance(&p, path), p))
            .min();
        match best {
            Some((d, p)) if d <= 2.max(path.len() / 4) => format!("did you mean {{{p}}}?"),
            _ => "name a token of the files, its groups and name separated by dots".into(),
        }
    }

    fn resolve(&mut self, i: usize, path: &str, what: &str) -> Option<usize> {
        let theme = self.tokens[i].theme.clone();
        match lookup(self.tokens, path, theme.as_deref()) {
            Found::One(j) => Some(j),
            Found::Missing => {
                let hint = self.nearest(path, Some(i));
                self.at(
                    i,
                    "DT.Alias",
                    Severity::Error,
                    format!("{what} {{{path}}} names no token"),
                    hint,
                );
                None
            }
            Found::Ambiguous(c) => {
                let names: Vec<String> = c
                    .iter()
                    .map(|&j| format!("{{{}}}", self.tokens[j].dotted()))
                    .collect();
                self.at(
                    i,
                    "DT.Alias",
                    Severity::Error,
                    format!(
                        "{what} {{{path}}} names a token of several themes, and this token has none"
                    ),
                    format!("name one of {}", names.join(", ")),
                );
                None
            }
        }
    }

    pub fn check(&mut self, pairs: &[Pair]) -> Checked {
        let n = self.tokens.len();
        let mut target = vec![None; n];
        for i in 0..n {
            if let Some(a) = self.tokens[i].alias.clone() {
                target[i] = self.resolve(i, &a, "the alias");
            }
        }
        let concrete = self.chains(&target);
        let mut kind = vec![None; n];
        let mut value = vec![None; n];
        for i in 0..n {
            let own = self.tokens[i].kind.clone();
            let end = concrete[i].and_then(|j| self.tokens[j].kind.clone());
            if let (Some(a), Some(b)) = (&own, &end)
                && a != b
                && self.tokens[i].alias.is_some()
            {
                let to = concrete[i]
                    .map(|j| self.tokens[j].dotted())
                    .unwrap_or_default();
                self.at(
                    i,
                    "DT.Type",
                    Severity::Error,
                    format!("the alias has type {a}, the token it ends at ({to}) has type {b}"),
                    format!("make both {b}, or alias a token of type {a}"),
                );
            }
            kind[i] = own.or(end);
            if self.tokens[i].alias.is_some() {
                continue;
            }
            let Some(k) = kind[i].clone() else {
                self.at(
                    i,
                    "DT.Type",
                    Severity::Error,
                    "the token has no type, and no group above it has one".into(),
                    "add \"$type\" to the token or to its group".into(),
                );
                continue;
            };
            if read::type_value(&k).is_none() {
                continue;
            }
            match read::value(&k, &self.tokens[i].value) {
                Ok(v) => value[i] = Some(v),
                Err(e) => {
                    let (rule, hint) = if k == "color" {
                        (
                            "DT.Colour",
                            "write it as #rrggbb (or #rrggbbaa), or as {\"colorSpace\": \"srgb\", \"components\": [r, g, b]}",
                        )
                    } else {
                        (
                            "DT.Value",
                            "write the value as the DTCG format gives it for its type",
                        )
                    };
                    self.at(
                        i,
                        rule,
                        Severity::Error,
                        format!("not a valid {k}: {e}"),
                        hint.into(),
                    );
                }
            }
            let mut inner = Vec::new();
            read::aliases_within(&self.tokens[i].value, &mut inner);
            for a in inner {
                self.resolve(i, &a, "the value's alias");
            }
        }
        let checked = self.contrast(pairs, &concrete, &kind, &value);
        Checked {
            target,
            kind,
            value,
            pairs: checked,
        }
    }

    /// The end of each alias chain; a cycle is reported once, at its first token.
    fn chains(&mut self, target: &[Option<usize>]) -> Vec<Option<usize>> {
        let mut concrete = vec![None; target.len()];
        for i in 0..target.len() {
            let mut seen = vec![i];
            let mut j = i;
            loop {
                match target[j] {
                    None => {
                        concrete[i] = self.tokens[j].alias.is_none().then_some(j);
                        break;
                    }
                    Some(k) => {
                        if let Some(pos) = seen.iter().position(|&x| x == k) {
                            let cycle = &seen[pos..];
                            if k == i && cycle.iter().all(|&x| x >= i) {
                                let mut names: Vec<String> =
                                    cycle.iter().map(|&x| self.tokens[x].dotted()).collect();
                                names.push(self.tokens[i].dotted());
                                self.at(
                                    i,
                                    "DT.Cycle",
                                    Severity::Error,
                                    format!("the aliases form a cycle: {}", names.join(" → ")),
                                    format!(
                                        "give {} a value instead of an alias",
                                        self.tokens[i].dotted()
                                    ),
                                );
                            }
                            break;
                        }
                        seen.push(k);
                        j = k;
                    }
                }
            }
        }
        concrete
    }

    fn contrast(
        &mut self,
        pairs: &[Pair],
        concrete: &[Option<usize>],
        kind: &[Option<String>],
        value: &[Option<(String, Option<Rgba>)>],
    ) -> Vec<PairResult> {
        let mut themes: Vec<Option<String>> = Vec::new();
        for t in self.tokens {
            if t.theme.is_some() && !themes.contains(&t.theme) {
                themes.push(t.theme.clone());
            }
        }
        if themes.is_empty() {
            themes.push(None);
        }
        let mut out: Vec<PairResult> = Vec::new();
        for (pi, p) in pairs.iter().enumerate() {
            let mut missing = Vec::new();
            for theme in &themes {
                let find = |path: &str| match lookup(self.tokens, path, theme.as_deref()) {
                    Found::One(i) => Some(i),
                    _ => None,
                };
                let (Some(fg), Some(bg)) = (find(&p.text), find(&p.background)) else {
                    missing.push(theme.clone().unwrap_or_default());
                    continue;
                };
                if out
                    .iter()
                    .any(|c| c.pair == pi && c.text == fg && c.background == bg)
                {
                    continue;
                }
                let colour = |i: usize| {
                    let c = concrete[i]?;
                    (kind[c].as_deref() == Some("color")).then_some(())?;
                    value[c].as_ref()?.1.map(|rgba| (c, rgba))
                };
                let in_theme = theme
                    .as_deref()
                    .map_or(String::new(), |t| format!(" in the {t} theme"));
                let (Some((cf, f)), Some((cb, b))) = (colour(fg), colour(bg)) else {
                    self.at_pair(
                        p,
                        "DT.Pair",
                        Severity::Error,
                        format!(
                            "{} or {} is not a valid colour{in_theme}",
                            p.text, p.background
                        ),
                        "pair two colour tokens".into(),
                    );
                    continue;
                };
                if b.a != 255 {
                    self.at_pair(p, "DT.Contrast", Severity::Warning, format!("the background {} is translucent{in_theme}: its contrast depends on what is below it, and is not checked", self.tokens[cb].dotted()), "pair the text with an opaque background".into());
                    continue;
                }
                let r = hundredths(contrast(f, b));
                if r < p.minimum {
                    let size = if p.large { "large" } else { "normal" };
                    let fix = match fix(f, b, p.minimum) {
                        Some((c, r2)) => format!(
                            "make {} {} (contrast {}:1), or change the background {}",
                            self.tokens[cf].dotted(),
                            c.hex(),
                            read::ratio(r2),
                            self.tokens[cb].dotted()
                        ),
                        None => format!(
                            "no text colour reaches {}:1 on this background: change {}",
                            read::ratio(p.minimum),
                            self.tokens[cb].dotted()
                        ),
                    };
                    self.at_pair(
                        p,
                        "DT.Contrast",
                        Severity::Error,
                        format!("{} on {}{in_theme}: contrast {}:1, below the {}:1 that {size} text needs (WCAG 2.2, 1.4.3)", self.tokens[fg].dotted(), self.tokens[bg].dotted(), read::ratio(r), read::ratio(p.minimum)),
                        fix,
                    );
                }
                out.push(PairResult {
                    pair: pi,
                    theme: theme.clone(),
                    text: fg,
                    background: bg,
                    ratio: r,
                });
            }
            if missing.len() == themes.len() {
                let named = |path: &str| {
                    themes
                        .iter()
                        .any(|t| matches!(lookup(self.tokens, path, t.as_deref()), Found::One(_)))
                };
                let path = if named(&p.text) {
                    &p.background
                } else {
                    &p.text
                };
                let hint = self.nearest(path, None);
                self.at_pair(
                    p,
                    "DT.Alias",
                    Severity::Error,
                    format!("the pair's {{{path}}} names no token"),
                    hint,
                );
            } else if !missing.is_empty() {
                self.at_pair(
                    p,
                    "DT.Pair",
                    Severity::Warning,
                    format!(
                        "{} on {} is not checked in the {} theme: a token is missing there",
                        p.text,
                        p.background,
                        missing.join(", ")
                    ),
                    "add the tokens to that theme, or name tokens of no theme".into(),
                );
            }
        }
        out
    }
}

/// Levenshtein distance, for the nearest path.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// The relative luminance of an opaque colour (WCAG 2.2).
fn luminance(c: Rgba) -> f64 {
    let ch = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.r) + 0.7152 * ch(c.g) + 0.0722 * ch(c.b)
}

/// The text colour as seen on an opaque background.
fn over(f: Rgba, b: Rgba) -> Rgba {
    let a = u32::from(f.a);
    let mix = |x: u8, y: u8| ((u32::from(x) * a + u32::from(y) * (255 - a) + 127) / 255) as u8;
    Rgba {
        r: mix(f.r, b.r),
        g: mix(f.g, b.g),
        b: mix(f.b, b.b),
        a: 255,
    }
}

/// The WCAG 2.2 contrast ratio of a text colour on an opaque background.
pub fn contrast(f: Rgba, b: Rgba) -> f64 {
    let (x, y) = (luminance(over(f, b)), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// A ratio in hundredths, rounded down: 4.499 does not pass 4.5.
pub fn hundredths(r: f64) -> u32 {
    (r * 100.0 + 1e-9).floor() as u32
}

/// The text colour nearest to `f`, moved towards black or white (whichever
/// contrasts more with the background), that reaches the minimum.
fn fix(f: Rgba, b: Rgba, minimum: u32) -> Option<(Rgba, u32)> {
    let black = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    let white = Rgba {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    let to: u32 = if contrast(black, b) >= contrast(white, b) {
        0
    } else {
        255
    };
    (1..=255u32).find_map(|t| {
        let m = |x: u8| ((u32::from(x) * (255 - t) + to * t + 127) / 255) as u8;
        let c = Rgba {
            r: m(f.r),
            g: m(f.g),
            b: m(f.b),
            a: f.a,
        };
        let r = hundredths(contrast(c, b));
        (r >= minimum).then_some((c, r))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba { r, g, b, a: 255 }
    }

    #[test]
    fn contrast_of_known_pairs() {
        assert_eq!(hundredths(contrast(rgb(0, 0, 0), rgb(255, 255, 255))), 2100);
        assert_eq!(
            hundredths(contrast(rgb(255, 255, 255), rgb(255, 255, 255))),
            100
        );
        // #767676 on white is the lightest grey that passes 4.5:1.
        assert_eq!(
            hundredths(contrast(rgb(0x76, 0x76, 0x76), rgb(255, 255, 255))),
            454
        );
        assert_eq!(
            hundredths(contrast(rgb(0x77, 0x77, 0x77), rgb(255, 255, 255))),
            447
        );
    }

    #[test]
    fn fixes_reach_the_minimum() {
        let (c, r) = fix(rgb(0x99, 0x99, 0x99), rgb(255, 255, 255), 450).unwrap();
        assert!(r >= 450 && c.r < 0x99, "{c:?} {r}");
        assert!(fix(rgb(0x80, 0x80, 0x80), rgb(0x80, 0x80, 0x80), 2000).is_none());
    }

    #[test]
    fn distances() {
        assert_eq!(distance("color.brand", "color.brnad"), 2);
        assert_eq!(distance("", "abc"), 3);
    }
}
