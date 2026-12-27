//! What changes from one generated file to another.

use std::collections::BTreeMap;

/// Lines added and removed between two texts: the common start and end
/// are set aside, then the longest common subsequence of the middle (or, for
/// a very large middle, the lines counted as a multiset).
pub fn delta(a: &str, b: &str) -> (usize, usize) {
    let x: Vec<&str> = a.lines().collect();
    let y: Vec<&str> = b.lines().collect();
    let pre = x.iter().zip(&y).take_while(|(u, v)| u == v).count();
    let suf = x[pre..]
        .iter()
        .rev()
        .zip(y[pre..].iter().rev())
        .take_while(|(u, v)| u == v)
        .count();
    let (x, y) = (&x[pre..x.len() - suf], &y[pre..y.len() - suf]);
    let common = if x.len() * y.len() <= 4_000_000 {
        let mut row = vec![0u32; y.len() + 1];
        for u in x {
            let mut diag = 0;
            for (j, v) in y.iter().enumerate() {
                let up = row[j + 1];
                row[j + 1] = if u == v { diag + 1 } else { up.max(row[j]) };
                diag = up;
            }
        }
        row[y.len()] as usize
    } else {
        let mut count: BTreeMap<&str, i64> = BTreeMap::new();
        for u in x {
            *count.entry(u).or_default() += 1;
        }
        y.iter()
            .filter(|v| {
                let c = count.entry(v).or_default();
                *c -= 1;
                *c >= 0
            })
            .count()
    };
    (y.len() - common, x.len() - common)
}

/// Generated files that others depend on: a component's WIT world, a C
/// header, a database schema, a service's HTTP API.
pub fn is_interface(path: &str) -> bool {
    path.ends_with(".wit")
        || path.ends_with(".h")
        || path.ends_with("schema.sql")
        || path.ends_with("/src/api.rs")
}

#[cfg(test)]
mod tests {
    use super::{delta, is_interface};

    #[test]
    fn interfaces() {
        assert!(is_interface("wasm-component/wit/pump.wit"));
        assert!(is_interface("rust-axum/src/api.rs"));
        assert!(is_interface("c-embedded/pump.h"));
        assert!(!is_interface("rust-axum/src/store.rs"));
    }

    #[test]
    fn lines_added_and_removed() {
        assert_eq!(delta("a\nb\nc\n", "a\nx\nc\n"), (1, 1));
        assert_eq!(delta("a\nb\n", "a\nb\nc\nd\n"), (2, 0));
        assert_eq!(delta("a\nb\nc\n", "c\n"), (0, 2));
        assert_eq!(delta("same\n", "same\n"), (0, 0));
    }
}
