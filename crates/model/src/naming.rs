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
        assert_eq!(plural("box"), "boxes");
        assert_eq!(plural("order_line"), "order_lines");
    }
}
