//! The model of the command line against the hand-written parser: every
//! command and flag the parser accepts is in `model/self/commands.tuml`,
//! and every one the model names is accepted; the MCP tools are those the
//! server answered before they came from the model.

use std::collections::BTreeSet;

use super::*;

/// The sources that read the command line, with the forms each reads alone
/// (empty: shared by several).
const PARSERS: &[(&str, &str, &[&str])] = &[
    ("main.rs", include_str!("main.rs"), &[]),
    ("reference.rs", include_str!("reference.rs"), &[]),
    (
        "patching.rs",
        include_str!("patching.rs"),
        &["Diff", "Fix", "Rebase"],
    ),
    ("change.rs", include_str!("change.rs"), &["Change"]),
    (
        "merge.rs",
        include_str!("merge.rs"),
        &["MergeModels", "SetupGit"],
    ),
    (
        "owners.rs",
        include_str!("owners.rs"),
        &["May", "Propose", "Approve"],
    ),
    (
        "plan.rs",
        include_str!("plan.rs"),
        &["PlanChange", "ApplyPlan"],
    ),
    ("agree.rs", include_str!("agree.rs"), &["Agree"]),
    ("conform.rs", include_str!("conform.rs"), &["Conform"]),
    ("roundtrip.rs", include_str!("roundtrip.rs"), &["LiftEdits"]),
    ("transform.rs", include_str!("transform.rs"), &["Transform"]),
    ("translate.rs", include_str!("translate.rs"), &["Translate"]),
    (
        "command_test.rs",
        include_str!("command_test.rs"),
        &["CommandTest", "CartridgeTest"],
    ),
    ("data.rs", include_str!("data.rs"), &["Read", "Edit"]),
    (
        "architecture.rs",
        include_str!("architecture.rs"),
        &["Architecture"],
    ),
    ("evaluate.rs", include_str!("evaluate.rs"), &["Evaluate"]),
    (
        "inquire.rs",
        include_str!("inquire.rs"),
        &["AskFor", "ReadAnswer"],
    ),
    ("ask.rs", include_str!("ask.rs"), &["Ask"]),
    ("agents.rs", include_str!("agents.rs"), &["AgentFiles"]),
    (
        "tokens/mod.rs",
        include_str!("tokens/mod.rs"),
        &["LiftTokens"],
    ),
    ("openapi.rs", include_str!("openapi.rs"), &["LiftOpenApi"]),
    (
        "lift.rs",
        include_str!("lift.rs"),
        &[
            "Lift",
            "LiftTuml",
            "LiftCheck",
            "LiftOutline",
            "LiftImpact",
            "LiftRank",
        ],
    ),
    (
        "trace.rs",
        include_str!("trace.rs"),
        &["Trace", "TraceDir", "TraceCoverage"],
    ),
    (
        "commands.rs",
        include_str!("commands.rs"),
        &["ListCommands"],
    ),
];

/// The flags a source reads: its string literals that start with `--`,
/// except those it passes to the Lean gate (`run_checker`) or to Git
/// (`git(&[`), and comments.
fn literals(source: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in source.lines() {
        let t = line.trim_start();
        if t.starts_with("//") || line.contains("run_checker") || line.contains("git(&[") {
            continue;
        }
        let mut rest = line;
        while let Some(i) = rest.find("\"--") {
            let word: String = rest[i + 1..]
                .chars()
                .take_while(|c| c.is_ascii_lowercase() || *c == '-')
                .collect();
            if word[2..].starts_with(|c: char| c.is_ascii_lowercase()) {
                out.insert(word);
            }
            rest = &rest[i + 3..];
        }
    }
    out
}

fn flags_of<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    let names: Vec<&str> = names.into_iter().collect();
    commands()
        .iter()
        .filter(|e| names.contains(&e.name.as_str()))
        .flat_map(|e| e.command.flags.iter().map(|f| f.spelling.clone()))
        .collect()
}

/// The words and aliases of every command.
fn words() -> BTreeSet<String> {
    commands()
        .iter()
        .flat_map(|e| std::iter::once(e.command.words.clone()).chain(e.command.aliases.clone()))
        .collect()
}

#[test]
fn every_form_names_its_flags_and_arguments_in_its_synopsis() {
    let mut names = BTreeSet::new();
    for e in commands() {
        let c = &e.command;
        assert!(names.insert(&e.name));
        assert!(!e.description.is_empty(), "{}: no description", e.name);
        assert!(!c.summary.is_empty(), "{}: no summary", e.name);
        let written: BTreeSet<String> = c
            .synopsis
            .split(|ch: char| !(ch.is_ascii_lowercase() || ch == '-'))
            .filter(|w| w.starts_with("--") && w.len() > 2)
            .map(str::to_string)
            .collect();
        let named: BTreeSet<String> = c.flags.iter().map(|f| f.spelling.clone()).collect();
        assert_eq!(written, named, "{}: the synopsis and the flags", e.name);
        for f in &c.flags {
            let value = match (&f.placeholder, f.choices.is_empty()) {
                (Some(p), _) => format!("{} {p}", f.spelling),
                (None, false) => format!("{} {}", f.spelling, f.choices.join("|")),
                (None, true) => f.spelling.clone(),
            };
            assert!(c.synopsis.contains(&value), "{}: {value}", e.name);
        }
        for a in &c.arguments {
            assert!(
                c.synopsis.contains(&a.placeholder),
                "{}: {}",
                e.name,
                a.placeholder
            );
        }
    }
}

#[test]
fn the_parser_reads_the_commands_of_the_model() {
    let main = PARSERS[0].1;
    let start = main.find("let result = match args.as_slice() {").unwrap();
    let end = start + main[start..].find("\n        _ => {").unwrap();
    // Each arm's pattern: its first word, and the second for `ir` and `setup`, with
    // alternatives (`"--help" | "-h"`).
    let block: String = main[start..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("[ \"", "[\"");
    let mut found = BTreeSet::new();
    let mut rest = block.as_str();
    while let Some(i) = rest.find("[\"") {
        rest = &rest[i + 2..];
        let word = &rest[..rest.find('"').unwrap()];
        let after = &rest[word.len() + 1..];
        if ["ir", "setup"].contains(&word) {
            let second = after.trim_start_matches(", \"");
            found.insert(format!("{word} {}", &second[..second.find('"').unwrap()]));
        } else {
            found.insert(word.to_string());
        }
        let mut alt = after;
        while let Some(next) = alt.strip_prefix(" | \"") {
            let w = &next[..next.find('"').unwrap()];
            found.insert(w.to_string());
            alt = &next[w.len() + 1..];
        }
    }
    let model: BTreeSet<String> = words()
        .into_iter()
        .map(|w| w.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(found, model, "the commands main.rs reads and the model");
}

#[test]
fn the_parser_reads_the_flags_of_the_model() {
    let words = words();
    let mut all = BTreeSet::new();
    for (file, source, forms) in PARSERS {
        let read: BTreeSet<String> = literals(source)
            .into_iter()
            .filter(|w| !words.contains(w))
            .collect();
        if !forms.is_empty() {
            let named = flags_of(forms.iter().copied());
            let extra: Vec<_> = read.difference(&named).collect();
            assert!(extra.is_empty(), "{file} reads {extra:?}, not in the model");
            let main = literals(PARSERS[0].1);
            let missing: Vec<_> = named
                .iter()
                .filter(|f| !read.contains(*f) && !main.contains(*f))
                .collect();
            assert!(missing.is_empty(), "{file} never reads {missing:?}");
        }
        all.extend(read);
    }
    let model = flags_of(commands().iter().map(|e| e.name.as_str()));
    assert_eq!(all, model, "the flags the parsers read and the model");
}

#[test]
fn the_tools_are_those_the_server_answers() {
    let mcp = include_str!("mcp.rs");
    let mut names = BTreeSet::new();
    for t in tools() {
        assert!(names.insert(&t.name), "{} twice", t.name);
        assert!(
            mcp.contains(&format!("\"{}\" =>", t.name)),
            "mcp.rs does not answer {}",
            t.name
        );
        let mut params = BTreeSet::new();
        for p in &t.parameters {
            assert!(params.insert(&p.name), "{}.{} twice", t.name, p.name);
        }
    }
}

#[test]
fn the_tools_are_listed_as_before() {
    let before: Value = serde_json::from_str(include_str!("../tests/mcp-tools.json")).unwrap();
    assert_eq!(tools_json(), before);
}

#[test]
fn usage_is_filled_within_its_columns() {
    let usage = usage();
    assert!(usage.starts_with("usage:\n  qed parse FILE.tuml"));
    for e in commands() {
        assert!(
            usage.contains(&format!("  qed {}", e.command.words)),
            "{}",
            e.name
        );
    }
    // A summary starts at its column.
    assert!(usage.contains(&format!("  qed lsp{}a language server", " ".repeat(19))));
}

#[test]
fn documents_keep_their_text_around_the_tables() {
    let doc = "# T\n\n<!-- qed tools -->\nold\n<!-- end qed tools -->\n\nafter\n";
    let new = update_docs(doc).unwrap();
    assert!(new.starts_with("# T\n\n<!-- qed tools -->\n| Tool | Does |\n"));
    assert!(new.ends_with(
        "to the person who decides, then the lists |\n<!-- end qed tools -->\n\nafter\n"
    ));
    assert_eq!(update_docs(&new).unwrap(), new);
}

#[test]
fn the_guide_and_the_instructions_are_rewritten_as_they_are() {
    for doc in [
        include_str!("../../../docs/guide/cli.md"),
        include_str!("../../../integrations/instructions.md"),
    ] {
        let once = update_docs(doc).unwrap();
        assert_eq!(update_docs(&once).unwrap(), once);
    }
}

/// The operations of the library (`model/self/library.tuml`) are named as
/// the commands or the tools they are.
#[test]
fn the_library_has_the_words_of_the_commands() {
    let text = include_str!("../../../model/self/library.tuml");
    let library = qed_model::tuml::parse(text).unwrap();
    let words = |name: &str| qed_model::tuml::names::words(name);
    for o in &library.operations {
        let name = words(&o.name);
        // `check all` is `qed check DIR`, and `diff patch` is `qed diff
        // --patch`; `read data` and `edit data` are `qed read` and `qed
        // edit`, and `read records` is `qed read --record`.
        let name = name.strip_suffix(" all").unwrap_or(&name);
        let name = [" patch", " data", " records"]
            .iter()
            .find_map(|end| name.strip_suffix(end))
            .unwrap_or(name);
        // `for` is a word of the language, which no operation is named with:
        // `inquire` is `qed ask-for`, and `answer` is `qed read-answer`.
        let name = match name {
            "inquire" => "ask-for",
            "answer" => "read-answer",
            name => name,
        };
        assert!(
            commands().iter().any(|c| c.command.words == name)
                || tools().iter().any(|t| t.name == name),
            "{name} is neither a command nor a tool"
        );
    }
}
