//! A model text cut where it was written (step 32b): the header and each
//! declaration, by the lines the parser read them on, with an identity
//! (`class Order`, `rule Order "non negative total"`). Tools that rewrite a
//! model (`qed apply`, moves, `qed fmt`, review pages) pair declarations by
//! identity and keep what was written: they never rely on where or how a
//! canonical print would put a declaration.

use std::collections::BTreeMap;

use super::syntax::{self, Decl};
use super::{Error, lexer};

/// A model text cut at its declarations.
pub(crate) struct Cut {
    /// The `Model …` sentence and the description after it, with the blank
    /// lines that follow.
    pub header: String,
    /// The lines of the `Model …` sentence, at the start of `header`.
    pub sentence: usize,
    /// Each declaration, its identity and its text with the blank lines
    /// after it.
    pub decls: Vec<(Decl, String, String)>,
}

impl Cut {
    pub fn of(text: &str) -> Result<Cut, Error> {
        let tokens = lexer::tokenize(text)?;
        let doc = syntax::parse(&tokens)?;
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let sentence = tokens
            .iter()
            .find(|t| t.tok == lexer::Tok::Period)
            .map_or(1, |t| t.pos.line as usize);
        let starts: Vec<usize> = doc.lines.iter().map(|l| *l as usize - 1).collect();
        let first = starts.first().copied().unwrap_or(lines.len());
        let span = |a: usize, b: usize| lines[a.min(lines.len())..b.min(lines.len())].concat();
        let decls = doc
            .decls
            .into_iter()
            .zip(starts.iter().enumerate())
            .map(|(d, (i, &a))| {
                let b = starts.get(i + 1).copied().unwrap_or(lines.len());
                let k = key(&d);
                (d, k, span(a, b))
            })
            .collect();
        Ok(Cut {
            header: span(0, first),
            sentence,
            decls,
        })
    }

    /// The header with another `Model …` sentence, its description as
    /// written.
    pub fn header_with(&self, sentence: &str) -> String {
        let rest: String = self
            .header
            .split_inclusive('\n')
            .skip(self.sentence)
            .collect();
        format!("{sentence}\n{rest}")
    }

    /// The text of each declaration by identity (the first, if two share
    /// one), without the blank lines after it.
    pub fn by_key(&self) -> BTreeMap<&str, &str> {
        let mut out = BTreeMap::new();
        for (_, k, t) in &self.decls {
            out.entry(k.as_str()).or_insert(t.trim_end());
        }
        out
    }
}

/// What a declaration declares: unique in a model that resolves.
pub(crate) fn key(d: &Decl) -> String {
    let words = |n: &syntax::Name| n.words.join(" ");
    match d {
        Decl::Enum { name, .. } | Decl::Class { name, .. } | Decl::Format { name, .. } => {
            format!("type {}", name.text)
        }
        Decl::TextMaximum { .. } => "text maximum".into(),
        Decl::Association { name, .. } => format!("association {}", name.text),
        Decl::Rule { name, context, .. } => format!("rule {} \"{name}\"", context.text),
        Decl::StateMachine { name, context, .. } => {
            format!("machine {} {}", context.text, name.text)
        }
        Decl::Derived { name, context, .. } => format!("derived {} {}", context.text, words(name)),
        Decl::Code { kind, name, .. } => format!("code {kind:?} {name}"),
        Decl::Operation { name, .. } => format!("operation {}", words(name)),
        Decl::Query(q) => format!("query {}", words(&q.name)),
        Decl::Requirement(r) => format!("requirement \"{}\"", r.name),
        Decl::Scenario(s) => format!("scenario \"{}\"", s.name),
        Decl::Examples(x) => format!("examples of {}", x.of.words()),
        Decl::Instance(i) => format!("instance {}", i.name.text),
        Decl::Preference(p) => format!("preference {} \"{}\"", p.context.text, p.name),
        Decl::Actor(a) => format!("actor {}", a.name.text),
        Decl::Right(r) => format!(
            "right {} {} {}",
            r.actor.text,
            r.query
                .as_ref()
                .map(|q| format!("query {}", words(q)))
                .or_else(|| r.class.as_ref().map(|c| c.text.clone()))
                .unwrap_or_default(),
            r.owner_end.as_ref().map(words).unwrap_or_default()
        ),
    }
}

/// Blocks, each with the blank lines after it, as one text ending with one
/// newline. A block as written follows the one before it as written; a new
/// block (`true`) gets a blank line before it.
pub(crate) fn joined(blocks: &[(String, bool)]) -> String {
    let mut out = String::new();
    for (b, new) in blocks {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        if *new && !out.is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(b);
    }
    format!("{}\n", out.trim_end())
}

/// The declarations of a patch under `Add:` and `Replace:` as they would
/// stand in a model, by identity.
pub(crate) fn patch_decls(blocks: &[String]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for b in blocks {
        let text = format!("Model M, version 1.\n\n{b}\n");
        if let Ok(c) = Cut::of(&text)
            && let [(_, k, t)] = c.decls.as_slice()
        {
            out.entry(k.clone())
                .or_insert_with(|| t.trim_end().to_string());
        }
    }
    out
}
