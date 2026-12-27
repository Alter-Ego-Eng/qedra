//! Every ```tuml example in README.md and docs/ must parse and already be in
//! canonical form, and every ```tpatch example must apply to the shop model
//! (`model/domain/shop.tuml`), or, for another model, to the empty model it
//! names (as a patch that creates a model does), so the documentation can
//! never drift from the language.

use std::path::{Path, PathBuf};

fn markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "book") {
                markdown_files(&p, out);
            }
        } else if p.extension().is_some_and(|e| e == "md") {
            out.push(p);
        }
    }
}

/// Every code block of language `lang`, with its location.
fn blocks(lang: &str) -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec![root.join("README.md")];
    markdown_files(&root.join("docs"), &mut files);
    let fence = format!("```{lang}");
    let mut out = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let mut lines = text.lines().enumerate();
        // Blocks nested in a ```` fence are examples of output, not models.
        let mut nested = false;
        while let Some((start, line)) = lines.next() {
            if line.trim().starts_with("````") {
                nested = !nested;
                continue;
            }
            if nested || line.trim() != fence {
                continue;
            }
            let mut block = String::new();
            for (_, l) in lines.by_ref() {
                if l.trim() == "```" {
                    break;
                }
                block.push_str(l);
                block.push('\n');
            }
            out.push((format!("{}:{}", file.display(), start + 1), block));
        }
    }
    out
}

/// The models an example uses that qed brings itself.
fn brought(text: &str) -> Vec<tuml::ir::Model> {
    tuml::tuml::workspace::used_models_from(text.to_string(), Default::default).unwrap()
}

#[test]
fn documented_models_parse_and_are_canonical() {
    let examples = blocks("tuml");
    for (at, block) in &examples {
        let printed = if tuml::tuml::target::is_target(block) {
            let target = tuml::tuml::target::parse(block).unwrap_or_else(|e| panic!("{at}: {e}"));
            tuml::tuml::target::print(&target)
        } else if tuml::tuml::transformation::is_transformation(block) {
            let t =
                tuml::tuml::transformation::parse(block).unwrap_or_else(|e| panic!("{at}: {e}"));
            tuml::tuml::transformation::print(&t)
        } else {
            // What `qed fmt` writes: the canonical layout, accepted phrases
            // and shortcuts kept as written (step 29).
            tuml::format_with(block, &brought(block)).unwrap_or_else(|e| panic!("{at}: {e}"))
        };
        assert_eq!(printed, *block, "{at}: example is not formatted");
    }
    assert!(examples.len() >= 5, "expected documented examples");
}

#[test]
fn documented_patches_apply_to_the_shop_model() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let shop = std::fs::read_to_string(root.join("model/domain/shop.tuml")).unwrap();
    let examples = blocks("tpatch");
    for (at, block) in &examples {
        // An answer that says no is one, in its canonical form (step 63b).
        if let Some(r) = tuml::tuml::reply::refusal(block) {
            let r = r.unwrap_or_else(|e| panic!("{at}: {e:?}"));
            assert_eq!(tuml::tuml::reply::print(&r).unwrap(), *block, "{at}");
            continue;
        }
        // A patch for another model shows how a patch creates a model: it
        // applies to the empty model its header names.
        let header = block.lines().next().unwrap_or_default();
        let model = match header
            .strip_prefix("Patch for ")
            .and_then(|r| r.split_once(", version "))
        {
            Some((name, version)) if name != "Shop" => {
                format!("Model {name}, version {}.\n", version.trim_end_matches('.'))
            }
            _ => shop.clone(),
        };
        tuml::apply(&model, block).unwrap_or_else(|e| panic!("{at}: {e}"));
    }
    assert!(!examples.is_empty(), "expected documented patches");
}
