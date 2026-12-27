//! The change set in a terminal: a badge, one sentence per change, then a
//! box per changed class or enumeration with its members, changed ones
//! marked and coloured, runs of unchanged ones folded. A changed line shows
//! what was removed (struck, red) and written (green) in place.

use std::collections::BTreeMap;

use qed_model::ir::Model;
use qed_model::tuml::{self, Element, ElementKind, PrintError};

use crate::changes::{Comparison, Item, Kind, badge, compare};
use crate::risk::Hazard;

/// ANSI styles, or none.
struct Paint(bool);

impl Paint {
    fn on(&self, code: &str, s: &str) -> String {
        if self.0 && !s.is_empty() {
            format!("\x1b[{code}m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    }
    fn kind(&self, k: Kind, s: &str) -> String {
        self.on(code(k), s)
    }
}

fn code(k: Kind) -> &'static str {
    match k {
        Kind::Added => "32",
        Kind::Changed => "33",
        Kind::Renamed => "34",
        Kind::Moved => "35",
        Kind::Removed => "31;9",
    }
}

/// Display width, counting each character as one column.
fn width(s: &str) -> usize {
    let mut n = 0;
    let mut esc = false;
    for c in s.chars() {
        match (esc, c) {
            (false, '\x1b') => esc = true,
            (true, 'm') => esc = false,
            (true, _) => {}
            _ => n += 1,
        }
    }
    n
}

/// Cut a plain line to `max` columns.
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// The line of a changed element with the differing words removed (struck)
/// and written (green), in place.
fn inline(p: &Paint, before: &str, after: &str) -> String {
    let (x, y): (Vec<&str>, Vec<&str>) = (before.split(' ').collect(), after.split(' ').collect());
    let pre = x.iter().zip(&y).take_while(|(u, v)| u == v).count();
    let suf = x[pre..]
        .iter()
        .rev()
        .zip(y[pre..].iter().rev())
        .take_while(|(u, v)| u == v)
        .count();
    let mut parts: Vec<String> = x[..pre].iter().map(|s| (*s).to_string()).collect();
    let gone = x[pre..x.len() - suf].join(" ");
    let new = y[pre..y.len() - suf].join(" ");
    // Without colours, as wdiff marks it: [-removed-]{+written+}.
    if !gone.is_empty() {
        parts.push(if p.0 {
            p.on("31;9", &gone)
        } else {
            format!("[-{gone}-]")
        });
    }
    if !new.is_empty() {
        parts.push(if p.0 {
            p.on("32", &new)
        } else {
            format!("{{+{new}+}}")
        });
    }
    parts.extend(y[y.len() - suf..].iter().map(|s| (*s).to_string()));
    parts.join(" ")
}

/// The review of a change for a terminal, `max` columns wide.
pub fn review(old: &Model, new: &Model, color: bool, max: usize) -> Result<String, PrintError> {
    let c = compare(old, new)?;
    review_of(&c, &crate::risk::hazards(&c), color, max)
}

/// [`review`] of states compared already, with their hazards.
pub fn review_of(
    c: &Comparison<'_>,
    hazards: &[Hazard],
    color: bool,
    max: usize,
) -> Result<String, PrintError> {
    let (old, new, items) = (c.old, c.new, &c.items);
    let p = Paint(color);
    let mut out = format!(
        "{}  {}\n",
        p.on("1", &format!("{}, version {}", new.name, new.version)),
        p.on("1", &badge(items))
    );
    if items.is_empty() {
        return Ok(out);
    }
    if !crate::risk::off() {
        out += &format!("{}\n", p.on("1", &crate::risk::summary(hazards)));
    }
    for h in hazards {
        out += &format!(
            "  {} {}: {}\n",
            h.category.icon(),
            p.on("1", h.category.words()),
            h.sentence
        );
        if let Some((b, a)) = &h.ranges {
            for l in crate::risk::number_line(b, a, 40) {
                out += &format!("      {}\n", p.on("2", &l));
            }
        }
    }
    out += &format!("{}\n", p.on("1", "Changes"));
    for i in crate::risk::review_order(items, hazards)
        .into_iter()
        .map(|k| &items[k])
    {
        out += &format!("  {} {}\n", p.kind(i.kind, i.kind.sign()), i.sentence);
    }
    // Marks by element id, on both sides.
    let mut after: BTreeMap<String, &Item> = BTreeMap::new();
    let mut before: BTreeMap<String, &Item> = BTreeMap::new();
    for i in items {
        if let Some(a) = &i.after {
            after.insert(a.id.clone(), i);
        }
        if let Some(b) = &i.before {
            before.insert(b.id.clone(), i);
        }
    }
    let followers: BTreeMap<String, ()> = items
        .iter()
        .flat_map(|i| i.follows.iter().map(|e| (e.id.clone(), ())))
        .collect();
    let old_elements = tuml::elements(old)?;
    let new_elements = tuml::elements(new)?;
    // Owners touched, in the order of the new model, then removed ones.
    let mut owners: Vec<String> = Vec::new();
    for i in items {
        for e in i.after.iter().chain(&i.before) {
            if !e.owner.is_empty() && !owners.contains(&e.owner) {
                owners.push(e.owner.clone());
            }
        }
    }
    let inner = max.saturating_sub(4).max(20);
    for owner in owners {
        let mut lines: Vec<String> = Vec::new();
        let mut unchanged = 0;
        let flush = |lines: &mut Vec<String>, n: &mut usize| {
            if *n > 0 {
                lines.push(p.on("2", &format!("  ⋯ {n} unchanged")));
                *n = 0;
            }
        };
        let mine = |e: &&Element| e.owner == owner && e.kind != ElementKind::Model;
        for e in new_elements.iter().filter(mine) {
            let text = cut(&e.text, inner - 2);
            if let Some(i) = after.get(&e.id) {
                flush(&mut lines, &mut unchanged);
                let shown = match (i.kind, &i.before) {
                    (Kind::Changed, Some(b)) => inline(&p, &cut(&b.text, inner - 2), &text),
                    (Kind::Renamed, Some(b)) => format!(
                        "{} {}",
                        p.kind(Kind::Renamed, &text),
                        p.on("2", &format!("(was {})", crate::changes::name(b)))
                    ),
                    (Kind::Moved, Some(b)) => format!(
                        "{} {}",
                        p.kind(Kind::Moved, &text),
                        p.on("2", &format!("(from {})", b.owner))
                    ),
                    (k, _) => p.kind(k, &text),
                };
                lines.push(format!("{} {shown}", p.kind(i.kind, i.kind.sign())));
            } else if followers.contains_key(&e.id) {
                flush(&mut lines, &mut unchanged);
                lines.push(format!("{} {}", p.on("2", "·"), p.on("2", &text)));
            } else if e.kind == ElementKind::Class
                || e.kind == ElementKind::Enum
                || e.kind == ElementKind::StateMachine
            {
                flush(&mut lines, &mut unchanged);
                lines.push(p.on("1", &format!("  {text}")));
            } else {
                unchanged += 1;
            }
        }
        flush(&mut lines, &mut unchanged);
        for e in old_elements.iter().filter(mine) {
            if let Some(i) = before.get(&e.id)
                && i.kind == Kind::Removed
            {
                lines.push(format!(
                    "{} {}",
                    p.kind(Kind::Removed, "-"),
                    p.kind(Kind::Removed, &cut(&e.text, inner - 2))
                ));
            }
        }
        let w = lines
            .iter()
            .map(|l| width(l))
            .max()
            .unwrap_or(0)
            .max(width(&owner) + 2);
        out += &format!(
            "\n╭─ {} {}╮\n",
            p.on("1", &owner),
            "─".repeat(w.saturating_sub(width(&owner) + 1))
        );
        for l in &lines {
            out += &format!("│ {l}{} │\n", " ".repeat(w - width(l)));
        }
        out += &format!("╰{}╯\n", "─".repeat(w + 2));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pump without its requirements: these tests edit its text, and
    /// the requirements would name what they rename or remove.
    static PUMP: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let text = include_str!("../../../model/domain/pump.tuml");
        let end = text.find("\nRequirement ").map_or(text.len(), |i| i + 1);
        text[..end].to_string()
    });

    #[test]
    fn plain_review_of_a_rename_and_a_range() {
        let new = PUMP.replace("Programmed", "Ready").replace(
            "rate: integer from 0 to 1200",
            "rate: integer from 0 to 1500",
        );
        let r = review(
            &tuml::parse(&PUMP).unwrap(),
            &tuml::parse(&new).unwrap(),
            false,
            100,
        )
        .unwrap();
        assert!(r.starts_with("Pump, version 1  ~1 ⇄1\n"), "{r}");
        assert!(
            r.contains("⇄ rename the state Programmed of Pump to Ready"),
            "{r}"
        );
        assert!(r.contains("╭─ Pump "), "{r}");
        assert!(r.contains("⋯"), "{r}");
        assert!(r.contains("(was Programmed)"), "{r}");
        // Every box line has the same width.
        let widths: Vec<usize> = r
            .lines()
            .filter(|l| l.starts_with('│'))
            .map(|l| l.chars().count())
            .collect();
        assert!(widths.windows(2).all(|w| w[0] == w[1]), "{r}");
    }

    #[test]
    fn colours_only_when_asked() {
        let new = PUMP.replace("Programmed", "Ready");
        let (o, n) = (tuml::parse(&PUMP).unwrap(), tuml::parse(&new).unwrap());
        assert!(!review(&o, &n, false, 100).unwrap().contains('\x1b'));
        assert!(review(&o, &n, true, 100).unwrap().contains("\x1b[34m"));
    }
}
