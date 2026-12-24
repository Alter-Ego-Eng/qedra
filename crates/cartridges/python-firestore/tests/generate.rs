//! The `python-firestore` cartridge: deterministic output matching the
//! committed files (`QED_BLESS=1` records them), the mapping of classes,
//! composition, keys and queries, the indexes and rules, the profile's
//! checks, and what it refuses. `scripts/check-firestore.sh` runs the
//! Python checks.

use std::path::Path;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_python_firestore::PythonFirestore;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn profile(text: &str) -> qed_mda::Profile {
    qed_mda::Profile::parse(text).unwrap()
}

fn shipped() -> qed_mda::Profile {
    profile(&std::fs::read_to_string(root().join("profiles/firestore.toml")).unwrap())
}

fn generate_with(
    text: &str,
    settings: Option<&qed_mda::Profile>,
) -> Result<Emitter, CartridgeError> {
    // As `qed gen` gives it: lowered.
    let model = qed_model::lowering::lower(&qed_model::tuml::parse(text).unwrap());
    let mut out = Emitter::default();
    PythonFirestore.generate(
        &Input {
            used: &[],
            model: &model,
            profile: "firestore",
            platform: None,
            cartridges: &["python-firestore".to_string()],
            settings,
        },
        &mut out,
    )?;
    Ok(out)
}

fn observatory() -> String {
    std::fs::read_to_string(root().join("model/fixtures/observatory.tuml")).unwrap()
}

fn file(out: &Emitter, name: &str) -> String {
    out.files()[name].clone()
}

#[test]
fn output_is_deterministic_and_committed() {
    let p = shipped();
    let a = generate_with(&observatory(), Some(&p)).unwrap();
    assert_eq!(
        a.files(),
        generate_with(&observatory(), Some(&p)).unwrap().files()
    );
    assert_eq!(
        a.files().keys().collect::<Vec<_>>(),
        [
            ".gitignore",
            "firestore.indexes.json",
            "firestore.rules",
            "observatory_firestore/__init__.py",
            "observatory_firestore/access.py",
            "observatory_firestore/contract.py",
            "observatory_firestore/model.py",
            "observatory_firestore/paths.py",
            "observatory_firestore/store.py",
            "pyproject.toml"
        ]
    );
    let bless = std::env::var_os("QED_BLESS").is_some();
    for (name, body) in a.files() {
        let path = root().join(format!(
            "generated/firestore/observatory/python-firestore/{name}"
        ));
        if bless {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();
            continue;
        }
        let committed = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            &committed,
            body,
            "{} is stale: run `qed gen firestore --model model/fixtures/observatory.tuml`",
            path.display()
        );
    }
}

#[test]
fn classes_become_collections_and_composition_subcollections() {
    let out = generate_with(&observatory(), Some(&shipped())).unwrap();
    let paths = file(&out, "observatory_firestore/paths.py");
    assert!(
        paths.contains("def exposure_path(telescope: str, campaign: str, exposure: str) -> str:\n"),
        "{paths}"
    );
    assert!(
        paths.contains("    return parent + \"/exposures/\" + check_key(exposure, \"exposure\")\n"),
        "{paths}"
    );
    let model = file(&out, "observatory_firestore/model.py");
    // A natural key with the profile's pattern; an identifier as the key.
    assert!(
        model.contains(
            "Value(name=\"digest\", kind=\"text\", length=64, pattern=r\"[0-9a-f]{64}\"),"
        ),
        "{model}"
    );
    assert!(model.contains("    key=\"code\",\n"), "{model}");
    // Generated ids, a version, immutability, parents and parts.
    assert!(
        model.contains("    key=None,\n    immutable=False,\n    concurrency=\"version\",\n"),
        "{model}"
    );
    assert!(
        model.contains("    key=\"digest\",\n    immutable=True,\n"),
        "{model}"
    );
    assert!(
        model.contains("    parent=\"Telescope\",\n    parts=(\"exposures\", \"notes\"),\n"),
        "{model}"
    );
    // Types and bounds: a measure with decimals, a bounded list, an
    // optional text, an initial value, a reference.
    assert!(model.contains("    seeing: float\n"), "{model}");
    assert!(
        model.contains("    tags: tuple[str, ...] = ()\n"),
        "{model}"
    );
    assert!(
        model.contains("    comment: str | None = None\n"),
        "{model}"
    );
    assert!(
        model.contains("    status: Status = \"Planned\"\n"),
        "{model}"
    );
    assert!(
        model.contains(
            "            pattern=r\"instruments/[^/]+\",\n            target=\"Instrument\",\n"
        ),
        "{model}"
    );
    let store = file(&out, "observatory_firestore/store.py");
    // Immutable classes have no update.
    let exposures = &store[store.find("class ExposureRepository").unwrap()..];
    let exposures = &exposures[..exposures.find("class NoteRepository").unwrap()];
    assert!(!exposures.contains("def update("), "{exposures}");
    assert!(store.contains("from observatory_tenancy import tenant as _context\n"));
}

#[test]
fn queries_become_methods_indexes_and_copies() {
    let out = generate_with(&observatory(), Some(&shipped())).unwrap();
    let store = file(&out, "observatory_firestore/store.py");
    for line in [
        "    def long_exposures(self, wanted: Band, minimum: int) -> Sequence[Read[Exposure]]:\n",
        "        query = client.collection_group(\"exposures\")\n",
        "        query = query.where(filter=FieldFilter(\"seconds\", \">=\", minimum))\n",
        "        query = query.order_by(\"seconds\", direction=firestore.Query.DESCENDING)\n",
        "            filter=FieldFilter(\"instrument__kind\", \"==\", \"Spectrograph\")\n",
        "        return contract.distinct(snap.get(\"band\") for snap in query.stream())\n",
        "    def pinned_notes(self, telescope: str, campaign: str) -> Sequence[Read[Note]]:\n",
        "        query = client.collection(parent + \"/notes\")\n",
    ] {
        assert!(store.contains(line), "{line}\n{store}");
    }
    let model = file(&out, "observatory_firestore/model.py");
    assert!(
        model.contains("            field=\"instrument__kind\",\n            reference=\"instrument\",\n            source=\"Instrument\",\n            attr=\"kind\",\n"),
        "{model}"
    );
    let indexes: serde_json::Value =
        serde_json::from_str(&file(&out, "firestore.indexes.json")).unwrap();
    let composite = indexes["indexes"].as_array().unwrap();
    assert_eq!(composite.len(), 3, "{indexes}");
    assert_eq!(
        composite[1],
        serde_json::json!({
            "collectionGroup": "exposures",
            "queryScope": "COLLECTION_GROUP",
            "fields": [
                {"fieldPath": "band", "order": "ASCENDING"},
                {"fieldPath": "seconds", "order": "DESCENDING"},
                {"fieldPath": "__name__", "order": "ASCENDING"}
            ]
        })
    );
    let overrides: Vec<&str> = indexes["fieldOverrides"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["fieldPath"].as_str().unwrap())
        .collect();
    assert_eq!(overrides, ["band", "instrument", "instrument__kind"]);
}

#[test]
fn rules_follow_the_roles_or_deny_every_client() {
    let out = generate_with(&observatory(), Some(&shipped())).unwrap();
    let rules = file(&out, "firestore.rules");
    assert!(rules.starts_with("rules_version = '2';\n"), "{rules}");
    assert!(
        rules.contains("    match /{path=**}/notes/{note} {\n      allow read: if hasRole('astronomer');\n      allow write: if false;\n"),
        "{rules}"
    );
    let none = profile(
        "name = \"firestore\"\ncartridges = [\"python-firestore\"]\n\n[firestore]\n\n[firestore.classes.Campaign]\nkey = \"code\"\n[firestore.classes.Exposure]\nkey = \"digest\"\n[firestore.classes.Note]\nkey = \"generated\"\n",
    );
    let out = generate_with(&observatory(), Some(&none)).unwrap();
    let rules = file(&out, "firestore.rules");
    assert!(
        rules.contains("    match /{document=**} {\n      allow read, write: if false;\n"),
        "{rules}"
    );
    assert!(!rules.contains("hasRole"), "{rules}");
    // No context: every call goes to the default database.
    let store = file(&out, "observatory_firestore/store.py");
    assert!(store.contains("        given = None\n"), "{store}");
}

const BASE: &str = "name = \"firestore\"\ncartridges = [\"python-firestore\"]\n\n[firestore]\n";

fn refusal(model: &str, settings: &str) -> String {
    let p = profile(&format!("{BASE}{settings}"));
    match generate_with(model, Some(&p)) {
        Err(CartridgeError::Unsupported { reason, .. }) => reason,
        other => panic!(
            "expected a refusal, got {:?}",
            other.map(|e| e.files().len())
        ),
    }
}

#[test]
fn the_profile_is_checked() {
    let m = "Model M, version 1.\n\nA Box has:\n  - code: identifier\n";
    for (settings, reason) in [
        ("context = \"tenancy\"\n", "not `module:function`"),
        ("package = \"my-store\"\n", "not a Python name"),
        ("database = \"Team A\"\n", "not a Firestore database id"),
        ("clients = \"read\"\n", "add `[firestore.roles.NAME]`"),
        (
            "[firestore.classes.Crate]\nimmutable = true\n",
            "the class `Crate`",
        ),
        (
            "[firestore.roles.reader]\nread = [\"Crate\"]\n",
            "the class `Crate`",
        ),
        (
            "[firestore.classes.Box]\nkey = \"size\"\n",
            "`size` is not an attribute",
        ),
        (
            "[firestore.classes.Box]\ncollection = \"Boxes\"\n",
            "lower-case words",
        ),
        (
            "[firestore.classes.Box]\nkey_pattern = \"a'b\"\n",
            "without quotes",
        ),
    ] {
        let r = refusal(m, settings);
        assert!(r.contains(reason), "{settings}: {r}");
    }
    assert!(qed_mda::Profile::parse(&format!("{BASE}concurrency = \"optimistic\"\n")).is_err());
    assert!(matches!(
        generate_with(
            m,
            Some(&profile(
                "name = \"firestore\"\ncartridges = [\"python-firestore\"]\n"
            ))
        ),
        Err(CartridgeError::Unsupported { .. })
    ));
}

#[test]
fn what_firestore_cannot_hold_safely_is_refused() {
    let head = "Model M, version 1.\n\nA Box has:\n  - code: identifier\n  - size: integer from 0 to 9\n  - weight: integer from 0 to 9\n  - label: optional text\n  - parts: list of Part\n\nA Part has:\n  - code: identifier\n\n";
    for (tail, reason) in [
        (
            "Query either small:\n  each Box such that the size is less than 3 or the weight is less than 3.\n",
            "disjunction",
        ),
        (
            "Query both small:\n  each Box such that the size is less than 3 and the weight is less than 3.\n",
            "two fields by inequality",
        ),
        (
            "Query small by weight:\n  each Box such that the size is less than 3, ordered by the weight.\n",
            "Firestore orders by `size` first",
        ),
        (
            "Query labelled:\n  each Box such that the label is equal to \"x\".\n",
            "optional",
        ),
        (
            "Query get:\n  each Box such that the size is equal to 3.\n",
            "already a method",
        ),
    ] {
        let r = refusal(&format!("{head}{tail}"), "");
        assert!(r.contains(reason), "{tail}: {r}");
    }
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - size: integer from 0 to 9\n",
        "",
    );
    assert!(r.contains("has no key"), "{r}");
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - code: identifier\n\nA Tag has:\n  - code: identifier\n\nAssociation Labels:\n  - boxes: list of Box\n  - tags: list of Tag\n",
        "",
    );
    assert!(r.contains("many-to-many"), "{r}");
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - code: identifier\n  - lid: Lid\n\nA Lid has:\n  - code: identifier\n",
        "",
    );
    assert!(r.contains("single contained object"), "{r}");
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - code: identifier\n  - lit: boolean, initially false\n\nState machine Life for a Box:\n  - states: Open (initial), Shut\n  - on close, Open becomes Shut\n",
        "",
    );
    assert!(r.contains("state machines"), "{r}");
}

#[test]
fn reserved_words_of_python_are_escaped() {
    let out = generate_with(
        "Model M, version 1.\n\nA Box has:\n  - code: identifier\n  - lambda: integer from 0 to 9\n",
        Some(&profile(BASE)),
    )
    .unwrap();
    let model = file(&out, "m_firestore/model.py");
    assert!(model.contains("    lambda_: int\n"), "{model}");
}
