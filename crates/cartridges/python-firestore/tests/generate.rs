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
    // A key written as a format: the format is its pattern, and names the
    // error.
    assert!(
        paths.contains(
            "    key = check_key(exposure, \"exposure\", r\"[0-9abcdef]{64}\", \"Digest\")\n"
        ),
        "{paths}"
    );
    let model = file(&out, "observatory_firestore/model.py");
    // A natural key with its format and lengths; an identifier as the key.
    assert!(
        model.contains(
            "            length=64,\n            min_length=64,\n            pattern=r\"[0-9abcdef]{64}\",\n            format=\"Digest\",\n"
        ),
        "{model}"
    );
    // The fewest values of a list, the fewest characters of its texts.
    assert!(
        model.contains("            fewest=1,\n            capacity=4,\n            length=20,\n            min_length=1,\n"),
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
    // The context module is first-party code: after the third-party
    // imports, before the package's own, each section apart.
    assert!(
        store.contains(
            "from google.cloud.firestore_v1.base_query import FieldFilter\n\nfrom observatory_tenancy import tenant as _context\n\nfrom . import access"
        ),
        "{store}"
    );
    // Paths check a key's pattern as writes do.
    assert!(
        paths.contains("    return \"telescopes/\" + check_key(telescope, \"telescope\")\n"),
        "{paths}"
    );
    assert!(
        paths.contains("check_key(campaign, \"campaign\", r\"C-[0-9]{2,6}\", \"CampaignCode\")"),
        "{paths}"
    );
    // Errors end in `Error` (ruff's N818).
    let contract = file(&out, "observatory_firestore/contract.py");
    for e in [
        "InvalidError(ValueError)",
        "NotFoundError(LookupError)",
        "ConflictError(RuntimeError)",
        "RefusedError(RuntimeError)",
        "DeniedError(PermissionError)",
    ] {
        assert!(contract.contains(&format!("class {e}:")), "{e}");
    }
}

#[test]
fn texts_name_collections_as_the_profile_does() {
    let m = "Model Lab, version 1.\n\nA Hypothesis has:\n  - code: identifier\n  - uses: list of Use\n\nA Use has:\n  - code: identifier\n";
    let named = profile(&format!(
        "{BASE}\n[firestore.classes.Hypothesis]\ncollection = \"hypotheses\"\n"
    ));
    let out = generate_with(m, Some(&named)).unwrap();
    let all: String = out.files().values().cloned().collect();
    assert!(!all.contains("hypothesises"), "{all}");
    let store = file(&out, "lab_firestore/store.py");
    assert!(
        store.contains("    \"\"\"The hypotheses at `hypotheses/{hypothesis}`.\"\"\"\n"),
        "{store}"
    );
    assert!(store.contains("The uses at `hypotheses/{hypothesis}/uses/{use}`."));
    // Without the profile's name, the shared plural (spelling only).
    let out = generate_with(m, Some(&profile(BASE))).unwrap();
    let store = file(&out, "lab_firestore/store.py");
    assert!(store.contains(&format!("The {} at", qed_mda::plural("hypothesis"))));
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
        // A query over a composed list reads the copy as a finder does.
        "    def campaign_spectra(\n        self, telescope: str, campaign: str\n    ) -> Sequence[Read[Exposure]]:\n",
        "        query = client.collection(parent + \"/exposures\")\n",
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
    // Composite indexes only where Firestore needs one: an equality with an
    // order or a range (long exposures, instrument exposures, urgent
    // campaigns, active telescopes); not for equalities alone (red spectra,
    // retired cameras).
    let composite = indexes["indexes"].as_array().unwrap();
    assert_eq!(composite.len(), 4, "{indexes}");
    let groups: Vec<&str> = composite
        .iter()
        .map(|i| i["collectionGroup"].as_str().unwrap())
        .collect();
    assert_eq!(
        groups,
        ["campaigns", "exposures", "exposures", "telescopes"],
        "{indexes}"
    );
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
    // Collection-group indexes: the fields of queries across parents (bands
    // in use, spectra, red spectra, campaigns opened before a day, recent
    // notes), and the reference held in a subcollection, which deletes and
    // copies look up across parents.
    assert_eq!(
        overrides,
        [
            "opened",
            "band",
            "instrument",
            "instrument__kind",
            "written"
        ]
    );
}

fn index_of(model: &str) -> serde_json::Value {
    let out = generate_with(model, Some(&profile(BASE))).unwrap();
    serde_json::from_str(&file(&out, "firestore.indexes.json")).unwrap()
}

#[test]
fn indexes_are_made_only_where_firestore_needs_them() {
    let head = "Model M, version 1.\n\nA Shelf has:\n  - code: identifier\n  - boxes: list of Box\n\nA Box has:\n  - code: identifier\n  - size: integer from 0 to 9\n  - weight: integer from 0 to 9\n  - open: boolean\n\nA Maker has:\n  - code: identifier\n  - city: text\n\nAssociation Makes:\n  - boxes: list of Box\n  - maker: Maker\n\nA Crate has:\n  - code: identifier\n  - size: integer from 0 to 9\n  - open: boolean\n\nAssociation Ships:\n  - crates: list of Crate\n  - maker: Maker\n\n";
    // Equalities alone: merged single-field indexes; across parents, those
    // of the collection group.
    let i = index_of(&format!(
        "{head}Query open small:\n  each Box such that the size is equal to 3 and the open is equal to true.\n\nQuery open crates:\n  each Crate such that the size is equal to 3 and the open is equal to true.\n"
    ));
    assert_eq!(i["indexes"], serde_json::json!([]), "{i}");
    let overrides: Vec<(&str, &str)> = i["fieldOverrides"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["collectionGroup"].as_str().unwrap(),
                o["fieldPath"].as_str().unwrap(),
            )
        })
        .collect();
    // The reference of a part (`boxes.maker`) is looked up across parents;
    // that of a top-level class (`crates.maker`) is not.
    assert_eq!(
        overrides,
        [("boxes", "maker"), ("boxes", "open"), ("boxes", "size")],
        "{i}"
    );
    // An equality with an order, or a range: a composite index.
    for tail in [
        "Query open by weight:\n  each Crate such that the open is equal to true, ordered by the size.\n",
        "Query open heavy:\n  each Box such that the open is equal to true and the weight is at least 3.\n",
        "Query heaviest:\n  each Crate such that the size is at least 1, ordered by the size, highest first.\n",
    ] {
        let i = index_of(&format!("{head}{tail}"));
        assert_eq!(i["indexes"].as_array().unwrap().len(), 1, "{tail}: {i}");
    }
    // One range alone: the automatic index of the collection.
    let i = index_of(&format!(
        "{head}Query small crates:\n  each Crate such that the size is at most 3.\n"
    ));
    assert_eq!(i["indexes"], serde_json::json!([]), "{i}");
}

#[test]
fn list_queries_read_copies_through_their_element() {
    let m = "Model Lab, version 1.\n\nA Hypothesis has:\n  - code: identifier\n  - uses: list of Use\n\nA Use has:\n  - code: identifier\n  - weight: integer from 1 to 9\n\nA Study has:\n  - code: identifier\n  - owner: text of at most 40 characters\n\nA Team has:\n  - code: identifier\n  - name: text of at most 40 characters\n\nAssociation Cites:\n  - uses: list of Use\n  - study: Study\n\nAssociation Leads:\n  - studies: list of Study\n  - team: Team\n\nAssociation Reviews:\n  - uses: list of Use\n  - reviewer: optional Team\n\n";
    let ok = format!(
        "{m}Query uses by owner for a Hypothesis with owner (text of at most 40 characters):\n  each use of the uses such that the owner of the study of the use is equal to the owner.\n\nQuery heavy uses by owner with owner (text of at most 40 characters):\n  each Use such that the owner of the study is equal to the owner and the weight is at least 5.\n"
    );
    let out = generate_with(&ok, Some(&profile(BASE))).unwrap();
    let model = file(&out, "lab_firestore/model.py");
    // One copy for both queries, kept in step by the writes of studies.
    assert_eq!(
        model.matches("field=\"study__owner\"").count(),
        1,
        "{model}"
    );
    assert!(
        model.contains(
            "Copy(field=\"study__owner\", reference=\"study\", source=\"Study\", attr=\"owner\")"
        ),
        "{model}"
    );
    let store = file(&out, "lab_firestore/store.py");
    assert!(
        store.contains("        query = client.collection(parent + \"/uses\")\n        query = query.where(filter=FieldFilter(\"study__owner\", \"==\", owner))\n"),
        "{store}"
    );
    // Through two associations, or through one that may be absent: refused.
    for (tail, reason) in [
        (
            "Query by team for a Hypothesis:\n  each use of the uses such that the name of the team of the study of the use is equal to \"x\".\n",
            "more than one association",
        ),
        (
            "Query reviewed for a Hypothesis:\n  each use of the uses such that the name of the reviewer of the use is equal to \"x\".\n",
            "may be absent",
        ),
    ] {
        let p = profile(BASE);
        let r = match generate_with(&format!("{m}{tail}"), Some(&p)) {
            Err(CartridgeError::Unsupported { reason, .. }) => reason,
            Ok(_) => panic!("{tail}: not refused"),
            Err(e) => panic!("{tail}: {e:?}"),
        };
        assert!(r.contains(reason), "{tail}: {r}");
    }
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
        ("line_length = 79\n", "is not from 88"),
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
    // A key with a format: the profile may repeat its pattern, never give
    // another.
    let coded = "Model M, version 1.\n\nA Code is text written as 2 digits.\n\nA Box has:\n  - code: text written as a Code\n";
    let keyed = "[firestore.classes.Box]\nkey = \"code\"\n";
    let r = refusal(coded, &format!("{keyed}key_pattern = \"[0-9]{{3}}\"\n"));
    assert!(r.contains("the format serves as the key's pattern"), "{r}");
    for settings in [
        keyed.to_string(),
        format!("{keyed}key_pattern = \"[0-9]{{2}}\"\n"),
    ] {
        let p = profile(&format!("{BASE}{settings}"));
        let out = generate_with(coded, Some(&p)).unwrap();
        let paths = file(&out, "m_firestore/paths.py");
        assert!(
            paths.contains("check_key(box, \"box\", r\"[0-9]{2}\", \"Code\")"),
            "{paths}"
        );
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
            "Query either small:\n  each Box such that (the size is less than 3 or the weight is less than 3) and the code is equal to \"b\".\n",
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
    let r = refusal("Model M, version 1.\n\nA Hue is one of: Red, Blue.\n", "");
    assert!(r.contains("nothing to store"), "{r}");
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - code: identifier\n\nA Tag has:\n  - code: identifier\n\nAssociation Labels:\n  - boxes: list of Box\n  - tags: list of Tag\n",
        "",
    );
    assert!(r.contains("many-to-many"), "{r}");
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - code: identifier\n  - lid: Lid\n  - spares: list of Lid\n\nA Lid has:\n  - code: identifier\n",
        "",
    );
    assert!(r.contains("in a list too"), "{r}");
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - code: identifier\n  - lit: boolean, initially false\n\nState machine Life for a Box:\n  - states: Open (initial), Shut\n  - on close, Open becomes Shut\n",
        "",
    );
    assert!(r.contains("state machines"), "{r}");
    // Every reason at once, each with its element.
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - size: integer from 0 to 9\n\nA Tag has:\n  - size: integer from 0 to 9\n\nAssociation Labels:\n  - boxes: list of Box\n  - tags: list of Tag\n",
        "",
    );
    let lines: Vec<&str> = r.lines().collect();
    assert_eq!(lines.len(), 3, "{r}");
    assert!(lines[1].starts_with("Tag: the class has no key"), "{r}");
    assert!(lines[2].starts_with("Labels: a many-to-many"), "{r}");
    // A class that holds itself, and one that another model defines.
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - code: identifier\n  - lid: Lid\n\nA Lid has:\n  - spare: optional Lid\n",
        "",
    );
    assert!(r.contains("an object of its own class"), "{r}");
    let r = refusal(
        "Model M, version 1.\n\nA Lid is defined in Lids.\n\nA Box has:\n  - code: identifier\n  - lid: reference to Lid\n",
        "",
    );
    assert!(r.contains("Lid is not in the model"), "{r}");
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

#[test]
fn times_are_datetimes_and_dates() {
    let m = "Model Diary, version 1.\n\nA Entry has:\n  - code: identifier\n  - created: moment\n  - day: date\n  - closed: optional moment\n  - holidays: list of at most 3 date\n\nQuery recent entries with earliest (moment):\n  each Entry such that the created is after the earliest, ordered by the created.\n\nQuery early entries with last (date):\n  each Entry such that the day is before the last.\n\nQuery days:\n  the distinct day of each Entry.\n";
    let out = generate_with(m, Some(&profile(BASE))).unwrap();
    let model = file(&out, "diary_firestore/model.py");
    assert!(
        model.contains("from dataclasses import dataclass\nfrom datetime import date, datetime\n"),
        "{model}"
    );
    for line in [
        "    created: datetime\n",
        "    day: date\n",
        "    closed: datetime | None = None\n",
        "    holidays: tuple[date, ...] = ()\n",
        "Value(name=\"created\", kind=\"moment\")",
        "Value(name=\"day\", kind=\"date\")",
    ] {
        assert!(model.contains(line), "{line}: {model}");
    }
    let store = file(&out, "diary_firestore/store.py");
    // A moment is compared as a timestamp, a date as its stored text.
    assert!(
        store.contains("from datetime import date, datetime\n"),
        "{store}"
    );
    assert!(
        store.contains("FieldFilter(\"created\", \">\", earliest)"),
        "{store}"
    );
    assert!(
        store.contains("FieldFilter(\"day\", \"<\", last.isoformat())"),
        "{store}"
    );
    assert!(store.contains("contract.loaded("), "{store}");
    let contract = file(&out, "diary_firestore/contract.py");
    assert!(contract.contains("must be a moment in UTC"), "{contract}");
}

#[test]
fn formats_bound_lengths_and_references_check_keys() {
    let m = "Model Lab, version 1.\n\nA Code is text written as 2 uppercase letters then 3 digits.\n> A project's code.\n\nA Project has:\n  - code: text written as a Code\n\nA Run has:\n  - name: identifier\n  - project: reference to Project\n";
    let p = profile(&format!(
        "{BASE}\n[firestore.classes.Project]\nkey = \"code\"\n"
    ));
    let out = generate_with(m, Some(&p)).unwrap();
    let model = file(&out, "lab_firestore/model.py");
    // The format alone gives the pattern and the lengths it fixes.
    assert!(
        model.contains(
            "Value(name=\"code\", kind=\"text\", length=5, min_length=5, pattern=r\"[A-Z]{2}[0-9]{3}\", format=\"Code\")"
        ) || model.contains("            length=5,\n            min_length=5,\n            pattern=r\"[A-Z]{2}[0-9]{3}\",\n"),
        "{model}"
    );
    // A reference holds a path whose key matches the target's pattern.
    assert!(
        model.contains("pattern=r\"projects/(?:[A-Z]{2}[0-9]{3})\""),
        "{model}"
    );
}

#[test]
fn contained_objects_are_maps_and_kinds_are_tagged() {
    let m = "Model Sites, version 1.\n\nA Project has:\n  - code: identifier\n  - settings: Settings\n  - pin: optional PinPoint\n  - elevation: Elevation\n\nA Settings has:\n  - level: integer from 0 to 9, initially 3\n\nA PinPoint has:\n  - latitude: integer from negative 90 to 90\n\nAn Elevation is abstract.\n\nA AutoElevation is a kind of Elevation.\n\nA ListedElevation is a kind of Elevation and has:\n  - heights: list of at most 8 integer from 0 to 9000\n\nQuery levelled projects with least (integer from 0 to 9):\n  each Project such that the level of the settings is at least the least.\n\nQuery listed projects:\n  each Project such that the elevation is a ListedElevation.\n";
    let out = generate_with(m, Some(&profile(BASE))).unwrap();
    let model = file(&out, "sites_firestore/model.py");
    for want in [
        "class Settings:",
        "class ListedElevation(Elevation):",
        "    settings: Settings\n",
        "    pin: PinPoint | None = None\n",
        "SETTINGS = Part(",
        "kind=\"union\"",
        "parts=(AUTO_ELEVATION, LISTED_ELEVATION)",
    ] {
        assert!(model.contains(want), "{want}\n{model}");
    }
    assert!(!model.contains("collection=\"settings"), "{model}");
    let store = file(&out, "sites_firestore/store.py");
    assert!(store.contains("\"settings.level\""), "{store}");
    assert!(store.contains("\"elevation.kind\""), "{store}");
    let indexes = file(&out, "firestore.indexes.json");
    assert!(!indexes.is_empty());
}

/// An object that belongs to one of two owners (`A Project belongs to a
/// Team or a PersonalSpace.`): two reference fields, each checked to exist
/// as references are, exactly one set on every write, and the objects of
/// one owner listed by its path.
#[test]
fn an_object_of_one_of_two_owners_refers_to_exactly_one() {
    let text = std::fs::read_to_string(root().join("model/fixtures/gate/owners.tuml")).unwrap();
    let p = profile(&format!(
        "{BASE}[firestore.classes.Team]\nkey = \"code\"\n\n[firestore.classes.PersonalSpace]\nkey = \"generated\"\n\n[firestore.classes.Project]\nkey = \"generated\"\n"
    ));
    let out = generate_with(&text, Some(&p)).unwrap();
    let model = file(&out, "workspaces_firestore/model.py");
    assert!(
        model.contains("    owners=(\"team\", \"space\"),\n"),
        "{model}"
    );
    assert!(model.contains("kind=\"reference\""), "{model}");
    let store = file(&out, "workspaces_firestore/store.py");
    assert!(
        store.contains("contract.check_owners(shape, {**(snap.to_dict() or {}), **data})"),
        "{store}"
    );
    assert!(
        store.contains("    def of_team(self, team: str) -> Sequence[Read[Project]]:"),
        "{store}"
    );
    assert!(
        store.contains("query = client.collection(\"projects\")"),
        "{store}"
    );
    assert!(
        store.contains("query = query.where(filter=FieldFilter(\"space\", \"==\", space))"),
        "{store}"
    );
    let contract = file(&out, "workspaces_firestore/contract.py");
    assert!(contract.contains("def check_owners(shape: Shape, data: Mapping[str, Any]) -> None:"));
}

/// The objects of one owner, newest first (`each Project such that the team
/// is equal to the wanted, ordered by the updated, highest first`): the
/// owner is given by its document's path, checked against the paths of its
/// collection, and filtered by equality on the reference field; the order
/// needs a composite index, which `firestore.indexes.json` declares.
#[test]
fn an_owners_objects_come_newest_first_with_their_index() {
    let text = std::fs::read_to_string(root().join("model/fixtures/gate/owners.tuml")).unwrap();
    let p = profile(&format!(
        "{BASE}[firestore.classes.Team]\nkey = \"code\"\n\n[firestore.classes.PersonalSpace]\nkey = \"generated\"\n\n[firestore.classes.Project]\nkey = \"generated\"\n"
    ));
    let out = generate_with(&text, Some(&p)).unwrap();
    let store = file(&out, "workspaces_firestore/store.py");
    for line in [
        "    def team_projects(self, wanted: str) -> Sequence[Read[Project]]:",
        "        _check(\"team_projects\", (wanted,))",
        "        query = query.where(filter=FieldFilter(\"team\", \"==\", wanted))",
        "        query = query.order_by(\"updated\", direction=firestore.Query.DESCENDING)",
        "        query = query.order_by(\"__name__\")",
        "Value(name=\"wanted\", kind=\"reference\", pattern=r\"teams/[^/]+\", target=\"Team\"),",
    ] {
        assert!(store.contains(line), "{line}\n{store}");
    }
    let indexes: serde_json::Value =
        serde_json::from_str(&file(&out, "firestore.indexes.json")).unwrap();
    assert_eq!(
        indexes["indexes"][0],
        serde_json::json!({
            "collectionGroup": "projects",
            "queryScope": "COLLECTION",
            "fields": [
                {"fieldPath": "team", "order": "ASCENDING"},
                {"fieldPath": "updated", "order": "DESCENDING"},
                {"fieldPath": "__name__", "order": "ASCENDING"},
            ],
        })
    );
    // `!=` leaves out the documents without the reference, which the model
    // has differ from every object: refused.
    let reason = refusal(
        "Model M, version 1.\n\nA Team has:\n  - code: identifier\n\nA Project has:\n  - code: identifier\n\nAssociation Owns:\n  - team: optional Team\n  - projects: list of Project\n\nQuery others with wanted (Team):\n  each Project such that the team is not equal to the wanted.\n",
        "[firestore.classes.Team]\nkey = \"code\"\n\n[firestore.classes.Project]\nkey = \"code\"\n",
    );
    assert!(reason.contains("absent"), "{reason}");
}

fn workspaces() -> (String, qed_mda::Profile) {
    let text = std::fs::read_to_string(root().join("model/fixtures/workspaces.tuml")).unwrap();
    let p = profile(
        &std::fs::read_to_string(root().join("model/fixtures/workspaces.firestore.toml")).unwrap(),
    );
    (text, p)
}

/// The projects a user can see (`the user of the space is equal to the
/// wanted or there is a member of the members of the team such that the
/// user of the member is equal to the wanted`): each branch looks up the
/// owners (the personal spaces, the members across every team and their
/// parents), then the projects by `in` in chunks of 30; the answers are
/// merged by path and sorted in memory, so only the members' collection
/// group needs an index of its own. The committed store is the generated
/// one (`scripts/check-firestore.sh` runs its tests).
#[test]
fn the_projects_a_user_can_see_are_merged_from_several_queries() {
    let (text, p) = workspaces();
    let out = generate_with(&text, Some(&p)).unwrap();
    for (name, body) in out.files() {
        let path = root().join(format!(
            "generated/firestore/workspaces/python-firestore/{name}"
        ));
        let committed = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(&committed, body, "{} is stale", path.display());
    }
    let store = file(&out, "workspaces_firestore/store.py");
    for line in [
        "        query = client.collection_group(\"members\")\n",
        "        owners = [snap.reference.parent.parent.path for snap in query.stream()]\n",
        "        owners = [snap.reference.path for snap in query.stream()]\n",
        "        for chunk in contract.chunks(owners):\n",
        "            query = query.where(filter=FieldFilter(\"team\", \"in\", chunk))\n",
        "            query = query.where(filter=FieldFilter(\"space\", \"in\", chunk))\n",
        "        answers = contract.merged(found, \"updated\", descending=True)\n",
    ] {
        assert!(store.contains(line), "{line}\n{store}");
    }
    let indexes: serde_json::Value =
        serde_json::from_str(&file(&out, "firestore.indexes.json")).unwrap();
    // A merged query sorted in memory needs only the members' group
    // override. The same query in pages has Firestore order each branch, so
    // each owner's projects have an index, by path where dates are equal.
    let composite: Vec<Vec<(&str, &str)>> = indexes["indexes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            assert_eq!(i["collectionGroup"], "projects");
            let fields = i["fields"].as_array().unwrap().iter();
            fields
                .map(|f| {
                    let name = f["fieldPath"].as_str().unwrap();
                    (name, f["order"].as_str().unwrap())
                })
                .collect()
        })
        .collect();
    let by = |owner| {
        vec![
            (owner, "ASCENDING"),
            ("updated", "DESCENDING"),
            ("__name__", "ASCENDING"),
        ]
    };
    assert_eq!(composite, [by("space"), by("team")]);
    let overrides: Vec<(&str, &str)> = indexes["fieldOverrides"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            (
                o["collectionGroup"].as_str().unwrap(),
                o["fieldPath"].as_str().unwrap(),
            )
        })
        .collect();
    // And those of references held in subcollections: is a revision still
    // referred to, in any project?
    let expected = [
        ("citations", "origin"),
        ("citations", "revision"),
        ("members", "user"),
    ];
    assert_eq!(overrides, expected);
}

/// What a merged query cannot be in Firestore is refused, with the reason.
#[test]
fn merged_queries_firestore_cannot_answer_are_refused() {
    let (text, p) = workspaces();
    let condition = "the user of the space is equal to the wanted or (there is a member of the members of the team such that the user of the member is equal to the wanted)";
    for (instead, reason) in [
        (
            "for each member of the members of the team, the user of the member is equal to the wanted",
            "`for each` over the list of another document",
        ),
        (
            "the user of the space is equal to the wanted or the length of the title is at least 3",
            "not a computed value",
        ),
    ] {
        let model = text.replace(condition, instead);
        let refused = match generate_with(&model, Some(&p)) {
            Err(CartridgeError::Unsupported { reason, .. }) => reason,
            other => panic!("{instead}: not refused ({:?})", other.map(|_| ())),
        };
        assert!(refused.contains(reason), "{instead}: {refused}");
    }
    // A projection of merged answers.
    let model = text.replace(
        &format!("each Project such that {condition}, ordered by the updated, highest first"),
        &format!("the title of each Project such that {condition}"),
    );
    let refused = match generate_with(&model, Some(&p)) {
        Err(CartridgeError::Unsupported { reason, .. }) => reason,
        other => panic!("projection: not refused ({:?})", other.map(|_| ())),
    };
    assert!(refused.contains("projection"), "{refused}");
}

/// Personal data as a document's key is in its path, and as the order of
/// pages in the position to go on after: both are refused, with the reason.
#[test]
fn personal_data_is_kept_out_of_paths_and_positions() {
    let m = "Model M, version 1.\n\nA Person has:\n  - email: text of at most 80 characters, personal data\n  - born: date, personal data\n  - joined: date\n";
    let r = refusal(m, "[firestore.classes.Person]\nkey = \"email\"\n");
    assert!(r.contains("in its path"), "{r}");
    let paged = |by: &str| {
        format!(
            "{m}\nQuery everyone:\n  each Person, ordered by the {by}, in pages of at most 50.\n"
        )
    };
    let generated = "[firestore.classes.Person]\nkey = \"generated\"\n";
    let r = refusal(&paged("born"), generated);
    assert!(r.contains("the position to go on after would hold"), "{r}");
    // Filtered by inequality and not ordered: Firestore orders by that value.
    let filtered = format!(
        "{m}\nQuery born later with earliest (date):\n  each Person such that the born is after the earliest, in pages of at most 50.\n"
    );
    let r = refusal(&filtered, generated);
    assert!(r.contains("the position to go on after would hold"), "{r}");
    let p = profile(&format!("{BASE}{generated}"));
    let out = generate_with(&paged("joined"), Some(&p)).unwrap();
    let model = file(&out, "m_firestore/model.py");
    assert!(
        model.contains("    email: str = _field(repr=False)\n"),
        "{model}"
    );
    assert!(model.contains("    joined: date\n"), "{model}");
}

/// What a query gives beside its answers, and its parameters, are refused
/// where no method could give or take them.
#[test]
fn what_is_beside_answers_and_asked_is_checked() {
    let m = "Model M, version 1.\n\nA House has:\n  - code: identifier\n\nA Visit has:\n  - code: identifier\n  - day: date\n\nAssociation Visits:\n  - visits: list of Visit\n  - house: House\n";
    for (query, reason) in [
        (
            "Query hosted:\n  each Visit with its house, ordered by the day, in pages of at most 5.",
            "a document beside answers in pages",
        ),
        (
            "Query hosted:\n  each Visit with its house such that the code is equal to \"a\" or the code is equal to \"b\".",
            "a document beside answers merged",
        ),
    ] {
        let r = refusal(&format!("{m}\n{query}\n"), "");
        assert!(r.contains(reason), "{query}: {r}");
    }
}

/// What a transformation cannot see is checked by the cartridge: a name
/// Firestore could not write, and a class inside itself.
#[test]
fn names_and_rounds_are_refused() {
    let m = "Model M, version 1.\n\nA Note has:\n  - code: identifier\n";
    let round = "Model M, version 1.\n\nA Folder has:\n  - code: identifier\n  - drawers: list of Drawer\n\nA Drawer has:\n  - code: identifier\n  - folders: list of Folder\n";
    for (model, settings, reason) in [
        (m, "claim = \"two words\"\n", "`two words` is not a name"),
        (
            m,
            "[firestore.roles.\"two words\"]\nread = [\"Note\"]\n",
            "`two words` is not a role name",
        ),
        (round, "", "the class is composed in itself"),
    ] {
        let r = refusal(model, settings);
        assert!(r.contains(reason), "{settings}: {r}");
    }
}
