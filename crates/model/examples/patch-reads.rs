//! What the patch parser says of each text of a JSON array on standard
//! input: an array with `null` for a text it reads and its first error for
//! one it refuses. `scripts/check-grammar-engines.py` compares the engines
//! that constrain an LLM with it, on thousands of texts in one process.

use std::io::Read;

fn main() {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("the texts");
    let texts: Vec<String> = serde_json::from_str(&input).expect("a JSON array of texts");
    let answers: Vec<Option<String>> = texts
        .iter()
        .map(|t| {
            let first = tuml::tuml::patch_problems(t).into_iter().next();
            first.map(|e| e.to_string())
        })
        .collect();
    println!("{}", serde_json::to_string(&answers).expect("JSON"));
}
