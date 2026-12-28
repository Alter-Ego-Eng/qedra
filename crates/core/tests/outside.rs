//! Cartridges written in qed and kept outside it (step 50), on the example
//! project `examples/exchange`: what they give, and what is told when a
//! part of them is wrong, where it is written. No gate is needed: the
//! script `scripts/check-exchange.sh` runs the example with one.

use std::path::PathBuf;

use qed_core::generating;
use qed_core::library::{Library, Operations, Settings, Severity, settings};
use qed_core::{Error, Tools, Workspace};
use qed_model::lexicon::Lexicon;

fn project() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/exchange")
}

const PARTS: [&str; 8] = [
    "exchange.toml",
    "metamodels/catalogue.tuml",
    "metamodels/options.tuml",
    "transformations/to-catalogue.tuml",
    "grammars/catalogue.print.ebnf",
    "models/market.tuml",
    "fixed/FORMAT.txt",
    "data/stock.cat",
];

/// The project held in memory, below `shop/`, with `change` made to a part.
fn texts(part: &str, from: &str, to: &str) -> Vec<(String, String)> {
    PARTS
        .iter()
        .map(|p| {
            let text = std::fs::read_to_string(project().join(p)).unwrap();
            let text = match *p == part {
                true => {
                    assert!(text.contains(from), "{part} has no {from:?}");
                    text.replace(from, to)
                }
                false => text,
            };
            (format!("shop/{p}"), text)
        })
        .collect()
}

fn library(texts: Vec<(String, String)>) -> Library {
    let settings = Settings {
        gateless: true,
        ..settings()
    };
    Library::open(Workspace::new(texts), settings).unwrap()
}

/// Every problem of `generate`, as `place message`.
fn told(texts: Vec<(String, String)>) -> Vec<String> {
    let g = library(texts)
        .generate("shop/models/market.tuml", "shop/exchange.toml")
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(g.files.is_empty() || g.problems.iter().all(|p| p.severity == Severity::Warning));
    g.problems
        .iter()
        .map(|p| match &p.location {
            Some(l) => format!("{}:{} {}", l.file, l.line, p.message),
            None => p.message.clone(),
        })
        .collect()
}

#[test]
fn a_cartridge_in_qed_makes_its_files_from_texts_in_memory() {
    let g = library(texts("", "", ""))
        .generate("shop/models/market.tuml", "shop/exchange.toml")
        .unwrap();
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    let paths: Vec<&str> = g.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["catalogue/FORMAT.txt", "catalogue/market.cat"]);
    let committed = std::fs::read_to_string(project().join("generated/catalogue/market.cat"));
    assert_eq!(g.files[1].text, committed.unwrap());
}

/// Its transformations use others (`using Titles`): beside them, then
/// qed's own.
#[test]
fn a_transformation_of_a_cartridge_uses_another() {
    let part = "transformations/to-catalogue.tuml";
    let title = "The title of an Instance is the value of the value of the first of the name slots of the instance.\n\n";
    let mut all = texts(part, title, "");
    let own = all.iter_mut().find(|(p, _)| p.ends_with(part)).unwrap();
    own.1 = own.1.replace("to Catalogue.", "to Catalogue using Titles.");
    let said = told(all.clone()).join("\n");
    assert!(
        said.contains("no transformation Titles, which ToCatalogue uses"),
        "{said}"
    );
    let used = "Transformation Titles, version 1, from Qed and Options.\n\n".to_string() + title;
    all.push(("shop/transformations/titles.tuml".into(), used));
    let g = library(all)
        .generate("shop/models/market.tuml", "shop/exchange.toml")
        .unwrap();
    assert!(g.problems.is_empty(), "{:?}", g.problems);
    let committed = std::fs::read_to_string(project().join("generated/catalogue/market.cat"));
    assert_eq!(g.files[1].text, committed.unwrap());
}

#[test]
fn a_wrong_part_is_told_where_it_is_written() {
    let one = |part: &str, from: &str, to: &str| {
        let all = told(texts(part, from, to));
        assert!(!all.is_empty(), "{part}: nothing is told of {to:?}");
        all.join("\n")
    };
    let line = |part: &str, what: &str| {
        let text = std::fs::read_to_string(project().join(part)).unwrap();
        text.lines().position(|l| l.contains(what)).unwrap() + 1
    };
    // The transformation, against its metamodels.
    let t = "transformations/to-catalogue.tuml";
    let said = one(t, "  - city: (the value", "  - town: (the value");
    let at = line(t, "Make a Supplier");
    assert_eq!(
        said,
        format!("shop/{t}:{at} Make Supplier from Instance: Supplier has no attribute \"town\"")
    );
    // One that fails only once it runs: the item that does.
    let price = "  - price: the value of the value";
    let said = one(t, price, "  - price: the value");
    let at = line(t, price);
    assert!(said.starts_with(&format!("shop/{t}:{at} Make ")), "{said}");
    // The grammar, by its rule.
    let g = "grammars/catalogue.print.ebnf";
    let said = one(g, "( city=SQL_STRING", "( town=SQL_STRING");
    assert_eq!(
        said,
        format!(
            "shop/{g}:{} supplier: a Supplier has no attribute town",
            line(g, "supplier returns")
        )
    );
    let said = one(g, "record returns Record =", "record returns Record");
    assert!(said.contains("expected \"=\""), "{said}");
    // A metamodel that does not read.
    let m = "metamodels/options.tuml";
    let said = one(m, "  - title: text", "  - title: txt");
    let at = line(m, "- title");
    assert!(said.starts_with(&format!("shop/{m}:{at} ")), "{said}");
}

#[test]
fn a_model_it_has_no_file_for_is_refused_at_its_element() {
    let all = told(texts("models/market.tuml", "  - name: \"lid\"\n", ""));
    let text = std::fs::read_to_string(project().join("models/market.tuml")).unwrap();
    let at = text
        .lines()
        .position(|l| l == "The Component Lid has:")
        .unwrap()
        + 1;
    assert_eq!(
        all,
        [format!(
            "shop/models/market.tuml:{at} a record needs a name"
        )]
    );
}

#[test]
fn a_value_marked_personal_is_refused_unless_the_profile_says_it_is_protected() {
    let mark = |texts: Vec<(String, String)>| -> Vec<(String, String)> {
        texts
            .into_iter()
            .map(|(n, t)| {
                let t = match n.ends_with("market.tuml") {
                    true => t.replacen(
                        "  - city: optional text\n",
                        "  - city: optional text, personal data\n",
                        1,
                    ),
                    false => t,
                };
                (n, t)
            })
            .collect()
    };
    let all = told(mark(texts("", "", "")));
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].contains("it is personal data"), "{all:?}");
    let protects = "[outside.catalogue]\nprotects = [\"personal\"]\n";
    assert!(
        told(mark(texts(
            "exchange.toml",
            "[outside.catalogue]\n",
            protects
        )))
        .is_empty()
    );
}

#[test]
fn settings_and_inputs_are_checked() {
    let said = |from: &str, to: &str| {
        let done = library(texts("exchange.toml", from, to))
            .generate("shop/models/market.tuml", "shop/exchange.toml");
        match done {
            Err(f) => f.message,
            Ok(g) => g
                .problems
                .iter()
                .map(|p| p.message.clone())
                .collect::<Vec<_>>()
                .join("\n"),
        }
    };
    let e = said("release = 1", "release = 100");
    assert!(e.contains("release: 100 is out of its range"), "{e}");
    let e = said("release = 1", "edition = 1");
    assert!(e.contains("Options has no attribute `edition`"), "{e}");
    let e = said("[\"model\", \"settings\"]", "[\"settings\", \"model\"]");
    assert!(e.contains("where ToCatalogue reads one of Options"), "{e}");
    let e = said("[\"model\", \"settings\"]", "[\"model\"]");
    assert!(e.contains("gives 1 inputs"), "{e}");
    let e = said("fixed/FORMAT.txt", "../secret.txt");
    assert!(e.contains("may leave the directory"), "{e}");
    let e = said("path = \"{model}.cat\"", "path = \"{town}.cat\"");
    assert!(e.contains("has no text `town`"), "{e}");
}

/// A link inside the project is no way out of it.
#[cfg(unix)]
#[test]
fn a_link_does_not_lead_out_of_the_project() {
    let dir = std::env::temp_dir().join(format!("qed-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for p in PARTS {
        let to = dir.join("project").join(p);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(project().join(p), to).unwrap();
    }
    std::fs::write(dir.join("secret.txt"), "a secret").unwrap();
    let copied = dir.join("project/fixed/FORMAT.txt");
    std::fs::remove_file(&copied).unwrap();
    std::os::unix::fs::symlink(dir.join("secret.txt"), &copied).unwrap();
    let ws = Workspace::on_disk();
    let name = |p: &str| dir.join("project").join(p).display().to_string();
    let lexicon = Lexicon::default();
    let tools = Tools {
        gate: None,
        lexicon: &lexicon,
        generic_hints: false,
        programs: None,
    };
    let profile = ws.profile_at(&name("exchange.toml")).unwrap();
    let made = generating::generate(&ws, &profile, Some(&name("models/market.tuml")), &tools);
    let failed = made.unwrap().failed;
    std::fs::remove_dir_all(&dir).unwrap();
    match failed {
        Some(Error::Misuse(m)) => assert!(m.contains("leads out of the directory"), "{m}"),
        other => panic!("{other:?}"),
    }
}

#[cfg(feature = "records")]
#[test]
fn a_data_file_is_read_and_edited_by_the_library() {
    let library = library(texts("", "", ""));
    let (file, grammar, metamodel) = (
        "shop/data/stock.cat",
        "shop/grammars/catalogue.print.ebnf",
        "shop/metamodels/catalogue.tuml",
    );
    let read = library.read_data(file, grammar, metamodel).unwrap();
    assert!(read.problems.is_empty(), "{:?}", read.problems);
    assert_eq!(read.records, 12);
    let one = library
        .read_records(file, grammar, metamodel, &["#10".into()])
        .unwrap();
    let one: serde_json::Value = serde_json::from_str(&one.json.unwrap()).unwrap();
    assert_eq!(
        (&one[0]["line"], &one[0]["referrerCount"]),
        (&9.into(), &3.into())
    );
    let edited = library
        .edit_data(
            file,
            grammar,
            metamodel,
            r##"{"set": {"#10": {"quantity": 2}}}"##,
        )
        .unwrap();
    let stock = std::fs::read_to_string(project().join("data/stock.cat")).unwrap();
    assert_eq!(
        edited.text.unwrap(),
        stock.replace("PART('lid',1,", "PART('lid',2,")
    );
    // What cannot be done is a problem of the result, never a failure.
    let refused = library
        .edit_data(file, grammar, metamodel, r##"{"remove": ["#10"]}"##)
        .unwrap();
    assert_eq!(refused.text, None);
    assert_eq!(refused.problems[0].rule, "Edit");
    let unread = library.edit_data(file, grammar, metamodel, "{").unwrap();
    assert_eq!(unread.problems[0].rule, "Read");
}

/// What qed's own cartridge for embedded C is made of gives the same bytes
/// kept outside it: nothing of a cartridge written in qed needs qed's build.
#[test]
fn a_built_in_cartridge_gives_the_same_bytes_kept_outside() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let inputs = r#"["bounded", "procedures", "model", "target"]"#;
    let profile = format!(
        r#"
name = "own"
cartridges = ["own-c", "c-embedded"]
[outside.own-c]
target = "c"
protects = ["personal"]
[[outside.own-c.steps]]
name = "header"
transformation = "c-embedded.tuml"
inputs = {inputs}
[[outside.own-c.steps]]
name = "source"
transformation = "c-embedded.tuml"
entry = "source"
inputs = {inputs}
[[outside.own-c.files]]
path = "{{model}}.h"
of = "header"
grammar = "c.print.ebnf"
[[outside.own-c.files]]
path = "{{model}}.c"
grammar = "c.print.ebnf"
"#
    );
    for model in ["pump", "sampler", "probe"] {
        let texts = vec![
            ("own.toml".to_string(), profile.clone()),
            (
                "c-embedded.tuml".to_string(),
                read("model/transformations/c-embedded.tuml"),
            ),
            (
                "c.print.ebnf".to_string(),
                read("model/grammar/c.print.ebnf"),
            ),
            (
                format!("{model}.tuml"),
                read(&format!("model/domain/{model}.tuml")),
            ),
        ];
        let g = library(texts)
            .generate(&format!("{model}.tuml"), "own.toml")
            .unwrap();
        assert_eq!(g.files.len(), 4, "{model}: {:?}", g.problems);
        for (own, built_in) in g.files[..2].iter().zip(&g.files[2..]) {
            assert_eq!(
                own.path.strip_prefix("own-c/"),
                built_in.path.strip_prefix("c-embedded/")
            );
            assert!(own.text == built_in.text, "{model}: {} differs", own.path);
        }
    }
}

/// A data file read by its grammar, a second step that reads what the first
/// made, and a file for each element of a list.
#[cfg(feature = "records")]
#[test]
fn a_step_reads_a_data_file_and_writes_a_file_for_each_part_of_it() {
    let texts = [
        (
            "tags.toml",
            r#"
name = "tags"
cartridges = ["tags"]
[outside.tags]
metamodels = ["tags.tuml"]
[[outside.tags.data]]
name = "stock"
file = "stock.txt"
grammar = "tags.print.ebnf"
metamodel = "Tags"
[[outside.tags.steps]]
name = "copy"
transformation = "copy.tuml"
inputs = ["stock"]
[[outside.tags.steps]]
name = "again"
transformation = "copy.tuml"
inputs = ["copy"]
[[outside.tags.files]]
path = "{model}/{name}.txt"
each = "tags"
grammar = "tags.print.ebnf"
rule = "tag"
"#,
        ),
        (
            "tags.tuml",
            "Model Tags, version 1.\n\nA Sheet has:\n  - tags: list of Tag\n\nA Tag has:\n  - name: text\n  - cents: integer\n",
        ),
        (
            "tags.print.ebnf",
            "sheet returns Sheet = { tags+=tag ? newline ? } ;\ntag returns Tag = name=WORD cents=INTEGER ;\n",
        ),
        (
            "copy.tuml",
            "Transformation Copy, version 1, from Tags to Tags.\n\nMake a Sheet from a Sheet:\n  - tags: each tag of the tags of the sheet such that the cents of the tag is greater than 0\n",
        ),
        ("stock.txt", "jug 1250\nfree 0\nbowl 700\n"),
        (
            "shop.tuml",
            "Model Shop, version 1.\n\nA Thing has:\n  - name: text\n",
        ),
    ];
    let texts: Vec<_> = texts.map(|(n, t)| (n.to_string(), t.to_string())).into();
    let g = library(texts.clone())
        .generate("shop.tuml", "tags.toml")
        .unwrap();
    let made: Vec<(&str, &str)> = g
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.text.as_str()))
        .collect();
    assert_eq!(
        made,
        [
            ("tags/shop/bowl.txt", "bowl 700"),
            ("tags/shop/jug.txt", "jug 1250")
        ],
        "{:?}",
        g.problems
    );
    // A data file that does not read is told at its line.
    let mut wrong = texts;
    wrong[4].1 = "jug 1250\nbowl much\n".into();
    let g = library(wrong).generate("shop.tuml", "tags.toml").unwrap();
    let p = &g.problems[0];
    let at = p.location.as_ref().unwrap();
    assert_eq!((at.file.as_str(), at.line, at.column), ("stock.txt", 2, 6));
}
