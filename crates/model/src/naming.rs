//! Naming conventions of the platform, written in qed
//! (`model/self/naming.tuml`, step 35e) and generated. Deterministic, documented in
//! `docs/guide/lowering.md`. Shared by the lowering in Rust (`qed-mda`) and
//! the transformation language (`the snake case of …`, step 34b).

/// `itemCount` or `OrderLine` to `item_count` or `order_line`: the
/// operation `snake` of `model/self/naming.tuml`, generated (step 35e).
pub fn snake(name: &str) -> String {
    crate::conventions::snake(name)
}

/// The English plural of the last word of a snake_case name, by spelling only:
/// `order_line` to `order_lines`, `category` to `categories`, `address` to
/// `addresses`. The operation `plural` of `model/self/naming.tuml`.
pub fn plural(name: &str) -> String {
    crate::conventions::plural(name)
}

/// `itemCount` to `item-count`: snake case with hyphens. The operation
/// `kebab` of `model/self/naming.tuml`.
pub fn kebab(name: &str) -> String {
    crate::conventions::kebab(name)
}

/// `Progress` or `OrderLine` to `progress` or `orderLine`: the first letter
/// in lowercase, as attributes are named. The operation `camel` of
/// `model/self/naming.tuml`.
pub fn camel(name: &str) -> String {
    crate::conventions::camel(name)
}

/// `itemCount` to `ITEM_COUNT`: the snake case in capital letters, as C
/// names the values of its enumerations. Written here rather than in
/// `model/self/naming.tuml` until the operation language has `the
/// uppercase of` (step 54d).
pub fn constant(name: &str) -> String {
    snake(name).to_ascii_uppercase()
}

/// `EUR` to `Eur`, `place` to `Place`, `itemCount` to `ItemCount`: a type
/// or a variant as Rust names it, the first letter capital and a name all
/// in capitals written as a word.
pub fn pascal(name: &str) -> String {
    let shouted = !name.contains(|c: char| c.is_ascii_lowercase());
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        out.push(if i == 0 {
            c.to_ascii_uppercase()
        } else if shouted {
            c.to_ascii_lowercase()
        } else {
            c
        });
    }
    out
}

/// `startInfusion` to `start infusion`: a name as models write it, each
/// capital letter a new word in lowercase.
pub fn words(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars() {
        if c.is_uppercase() {
            s.push(' ');
            s.extend(c.to_lowercase());
        } else {
            s.push(c);
        }
    }
    s
}

/// The first line of a description, for a note that has one line: a line
/// break in a `//` note would write the rest of the text as code.
pub fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or_default().trim_end()
}

/// A text on one line: its line breaks and runs of spaces one space each.
pub fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `start infusion` to `Start infusion`: the first letter capital.
pub fn sentence_case(text: &str) -> String {
    let mut c = text.chars();
    c.next()
        .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// `How a label rounds.` to `how a label rounds`: a sentence as a part of
/// another, its first letter in lowercase and without its last period.
pub fn phrase(text: &str) -> String {
    let mut c = text.trim_end_matches('.').chars();
    c.next()
        .map_or(String::new(), |f| f.to_lowercase().chain(c).collect())
}

/// "a" or "an", decided from spelling only (deterministic): "an" before a vowel,
/// except before a "you" or "w" sound spelled U+consonant+vowel (Unary, Unit,
/// User), "Eu" (Euro) or "One"; from the first letter, past any symbol
/// before it (`"[u8; 4]"`).
pub fn article(name: &str, capital: bool) -> &'static str {
    let l: Vec<char> = name
        .trim_start_matches(|c: char| !c.is_ascii_alphabetic())
        .chars()
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let vowel = |c: Option<&char>| matches!(c, Some('a' | 'e' | 'i' | 'o' | 'u'));
    let an = match l.first() {
        Some('a' | 'i') => true,
        Some('e') => l.get(1) != Some(&'u'),
        Some('o') => !l.starts_with(&['o', 'n', 'e']),
        Some('u') => !(!vowel(l.get(1)) && l.get(1).is_some() && vowel(l.get(2))),
        _ => false,
    };
    match (an, capital) {
        (true, true) => "An",
        (false, true) => "A",
        (true, false) => "an",
        (false, false) => "a",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_case() {
        assert_eq!(snake("itemCount"), "item_count");
        assert_eq!(snake("OrderLine"), "order_line");
        assert_eq!(snake("IRVersion"), "ir_version");
        assert_eq!(snake("total"), "total");
        assert_eq!(snake("address2Line"), "address2_line");
    }

    #[test]
    fn plurals() {
        assert_eq!(plural("order"), "orders");
        assert_eq!(plural("category"), "categories");
        assert_eq!(plural("day"), "days");
        assert_eq!(plural("address"), "addresses");
        assert_eq!(plural("hypothesis"), "hypotheses");
        assert_eq!(plural("analysis"), "analyses");
        assert_eq!(plural("axis"), "axes");
        assert_eq!(plural("status"), "statuses");
        assert_eq!(plural("sis"), "sises");
        assert_eq!(plural("box"), "boxes");
        assert_eq!(plural("order_line"), "order_lines");
    }
}
