//! The layout of generated Rust expressions agrees with rustfmt: random
//! expressions of every kind the generators write, laid out as statements,
//! are left unchanged by rustfmt (when rustfmt is installed, as in
//! CI). The expressions are random but fixed by a seed, so a failure repeats.

use std::io::Write;
use std::process::{Command, Stdio};

use qed_cartridge_api::rust_layout::{Doc, starts_with_block, statement};

/// A small deterministic generator (xorshift).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len() as u64) as usize]
    }
}

const NAMES: &[&str] = &[
    "x",
    "self.total",
    "self.count",
    "amount",
    "self.remaining_capacity",
    "self.largest_accepted_delivery_weight",
    "item",
    "150",
    "\"not empty: rule R.ListEnd\"",
];
const LISTS: &[&str] = &[
    "self.readings",
    "self.items",
    "deliveries",
    "self.recent_measurements",
];

/// Precedence of an operator: higher binds tighter.
fn prec(op: &str) -> u8 {
    match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" | "<" | "<=" | ">" | ">=" => 3,
        "+" | "-" => 4,
        _ => 5,
    }
}

/// The precedence of a generated expression, as an operand.
fn prec_of(d: &Doc) -> u8 {
    match d {
        Doc::Binary(op, ..) => prec(op),
        Doc::If(..) | Doc::Closure(..) => 0,
        Doc::Wrap(o, ..) if o == "!" || o == "-" => 6,
        _ => 7,
    }
}

fn operand(d: Doc, min: u8) -> Doc {
    if prec_of(&d) < min {
        Doc::wrap("(", d, ")")
    } else {
        d
    }
}

fn random(r: &mut Rng, depth: u32) -> Doc {
    let choice = if depth == 0 { 0 } else { r.below(10) };
    match choice {
        0 | 1 => Doc::atom(r.pick(NAMES)),
        2 | 3 => {
            let op = r.pick(&["||", "&&", "==", "<", "<=", "+", "-", "*"]);
            let p = prec(op);
            let l = random(r, depth - 1);
            let rhs = random(r, depth - 1);
            let left_min = if p == 3 { 4 } else { p };
            let l = if starts_with_block(&l) {
                Doc::wrap("(", l, ")")
            } else {
                operand(l, left_min)
            };
            Doc::binary(op, l, operand(rhs, p + 1))
        }
        4 => {
            let n = 1 + r.below(3);
            let args = (0..n).map(|_| random(r, depth - 1)).collect();
            let f = r.pick(&["f", "Decimal::from", "core::hint::select_unpredictable"]);
            Doc::call(f, args)
        }
        5 => {
            let var = r.pick(&["reading", "item", "delivery"]);
            let body = random(r, depth - 1);
            let q = r.pick(&["all", "any", "map"]);
            let c = Doc::atom(r.pick(LISTS))
                .method("iter", vec![])
                .method(q, vec![Doc::closure(format!("|&{var}|"), body)]);
            if q == "map" {
                c.method("sum::<i64>", vec![])
            } else {
                c
            }
        }
        6 => Doc::atom(r.pick(LISTS))
            .method(r.pick(&["first", "last"]), vec![])
            .method("cloned", vec![])
            .method("expect", vec![Doc::atom("\"not empty: rule R.ListEnd\"")]),
        7 => Doc::if_else(
            random(r, depth - 1),
            random(r, depth - 1),
            Some(random(r, depth - 1)),
        ),
        8 if r.below(2) == 0 => Doc::wrap("!", operand(random(r, depth - 1), 6), ""),
        // rustfmt removes parentheses around parentheses.
        8 => match random(r, depth - 1) {
            d @ Doc::Wrap(..) => d,
            d => Doc::wrap("(", d, ")"),
        },
        _ => Doc::Repeat {
            var: "p".to_string(),
            start: Box::new(random(r, depth - 1)),
            rounds: "150".to_string(),
            stop: Box::new(random(r, depth - 1)),
            step: Box::new(random(r, depth - 1)),
        },
    }
}

fn rustfmt_available() -> bool {
    Command::new("rustfmt")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// The functions of `code` that rustfmt writes otherwise, both ways.
fn rewritten(code: &str) -> Vec<String> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024", "--emit", "stdout"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(code.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    // `--check` succeeds on what it reads from standard input, even when it
    // finds differences: compare what rustfmt writes.
    let written = String::from_utf8_lossy(&out.stdout);
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{errors}");
    let functions = |s: &str| -> Vec<String> { s.split("\n    fn ").map(String::from).collect() };
    let (have, want) = (functions(code), functions(&written));
    assert_eq!(have.len(), want.len(), "{written}");
    let pairs = have.iter().zip(&want).filter(|(a, b)| a != b);
    pairs
        .map(|(a, b)| format!("generated:\n{a}\nrustfmt:\n{b}"))
        .collect()
}

/// Statements at the two depths the generators write them: a rule's
/// `let holds = …;` in a method, an effect inside a match arm.
fn file(statements: &[(usize, String)]) -> String {
    let mut s = String::from("impl A {\n");
    for (indent, st) in statements {
        if *indent == 8 {
            s.push_str(&format!("    fn f(&self) {{\n{st}    }}\n"));
        } else {
            s.push_str(&format!(
                "    fn g(&mut self) {{\n        match s {{\n            S::A => {{\n{st}            }}\n        }}\n    }}\n"
            ));
        }
    }
    s.push_str("}\n");
    s
}

#[test]
fn random_expressions_are_laid_out_as_rustfmt_does() {
    if !rustfmt_available() {
        return;
    }
    let mut r = Rng(0x9e37_79b9_7f4a_7c15);
    let heads = ["let holds =", "self.total =", "self.count +=", ""];
    let mut statements = Vec::new();
    for round in 0..400 {
        let depth = 1 + (round % 4) as u32;
        let d = random(&mut r, depth);
        let head = heads[r.below(heads.len() as u64) as usize];
        let indent = if r.below(2) == 0 { 8 } else { 16 };
        // An expression statement is a call, as the generators write one.
        let d = if head.is_empty() {
            Doc::atom("self.items").method("push", vec![d])
        } else {
            d
        };
        statements.push((indent, statement(indent, head, &d, ";")));
    }
    // A file per hundred statements.
    let chunks = statements.chunks(100);
    let mut wrong: Vec<String> = chunks.flat_map(|c| rewritten(&file(c))).collect();
    wrong.sort_by_key(String::len);
    let shown = wrong.iter().take(8).cloned().collect::<Vec<_>>();
    assert!(
        wrong.is_empty(),
        "rustfmt lays {} of {} out differently:\n{}",
        wrong.len(),
        statements.len(),
        shown.join("\n\n")
    );
}
