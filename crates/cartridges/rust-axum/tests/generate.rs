//! Every model qed ships lowers and generates for both deployment profiles,
//! and the generated Rust is rustfmt-clean (checked when rustfmt is
//! installed, as in CI). That the shop service compiles, passes clippy and
//! behaves as its model says is checked by CI (`scripts/e2e-local.sh`).

use std::io::Write;
use std::process::{Command, Stdio};

use qed_cartridge_api::{Cartridge, Emitter, Input};
use qed_cartridge_rust_axum::RustAxum;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const MODELS: &[&str] = &[
    "model/domain/shop.tuml",
    "model/fixtures/described.tuml",
    "model/fixtures/shop-refunds.tuml",
    "model/fixtures/parts.tuml",
    "model/domain/pump.tuml",
    "model/fixtures/bom.tuml",
    "model/fixtures/bookings.tuml",
    "model/fixtures/site.tuml",
];

fn generate(model_path: &str, profile: &str) -> Emitter {
    let text = std::fs::read_to_string(format!("{ROOT}/{model_path}")).unwrap();
    let model = qed_model::tuml::parse(&text).unwrap();
    let toml = std::fs::read_to_string(format!("{ROOT}/profiles/{profile}.toml")).unwrap();
    let profile_spec = qed_mda::Profile::parse(&toml).unwrap();
    let platform = qed_mda::lower(&model, &profile_spec).unwrap();
    let mut out = Emitter::default();
    RustAxum
        .generate(
            &Input {
                used: &[],
                model: &model,
                profile,
                platform: Some(&platform),
                cartridges: &["rust-axum".to_string()],
                settings: None,
            },
            &mut out,
        )
        .unwrap_or_else(|e| panic!("{model_path} ({profile}): {e}"));
    out
}

fn rustfmt_available() -> bool {
    Command::new("rustfmt")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn rustfmt_clean(code: &str) -> Result<(), String> {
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
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let written = String::from_utf8_lossy(&out.stdout);
    let same = code.lines().zip(written.lines());
    let at = same.take_while(|(a, b)| a == b).count();
    if written == code {
        return Ok(());
    }
    let from = |s: &str| s.lines().skip(at).take(6).collect::<Vec<_>>().join("\n");
    Err(format!(
        "generated:\n{}\nrustfmt:\n{}",
        from(code),
        from(&written)
    ))
}

#[test]
fn every_model_generates_rustfmt_clean_rust() {
    let check = rustfmt_available();
    for model in MODELS {
        for profile in ["local", "cloud"] {
            let out = generate(model, profile);
            assert!(out.files().contains_key("src/model.rs"));
            if !check {
                continue;
            }
            for (path, code) in out.files() {
                if path.ends_with(".rs")
                    && let Err(diff) = rustfmt_clean(code)
                {
                    panic!("{model} ({profile}) {path} is not rustfmt-clean:\n{diff}");
                }
            }
        }
    }
}

/// Every model and fixture that services generate for (others are refused
/// with a reason, checked elsewhere) is rustfmt-clean.
#[test]
fn every_fixture_generates_rustfmt_clean_rust() {
    if !rustfmt_available() {
        return;
    }
    every_service(|at, file, code| {
        if let Err(diff) = rustfmt_clean(code) {
            panic!("{at} {file} is not rustfmt-clean:\n{diff}");
        }
    });
}

/// `look` at each Rust file of the service of each model that has one.
fn every_service(look: impl Fn(&str, &str, &str)) {
    let toml = std::fs::read_to_string(format!("{ROOT}/profiles/local.toml")).unwrap();
    let profile = qed_mda::Profile::parse(&toml).unwrap();
    let mut paths: Vec<_> = ["model/domain", "model/fixtures"]
        .iter()
        .flat_map(|d| std::fs::read_dir(format!("{ROOT}/{d}")).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "tuml"))
        .collect();
    paths.sort();
    let mut checked = 0;
    for path in &paths {
        let text = std::fs::read_to_string(path).unwrap();
        let Ok(model) = qed_model::tuml::parse(&text) else {
            continue;
        };
        let Ok(platform) = qed_mda::lower(&model, &profile) else {
            continue;
        };
        let mut out = Emitter::default();
        let input = Input {
            used: &[],
            model: &model,
            profile: "local",
            platform: Some(&platform),
            cartridges: &["rust-axum".to_string()],
            settings: None,
        };
        if RustAxum.generate(&input, &mut out).is_err() {
            continue;
        }
        checked += 1;
        for (file, code) in out.files() {
            if file.ends_with(".rs") {
                look(&path.display().to_string(), file, code);
            }
        }
    }
    assert!(checked >= 13, "only {checked} models generate services");
}

/// The statement of a call to the database, when it is not a text fixed when
/// the service is compiled: a constant, a literal, or a name bound to them.
fn unfixed_statement(code: &str) -> Option<String> {
    let calls = [
        "query",
        "query_opt",
        "query_one",
        "query_raw",
        "execute",
        "batch_execute",
        "prepare",
    ];
    let fixed = |x: &str| {
        x.starts_with('"')
            || x.starts_with("r#\"")
            || !x.is_empty()
                && x.chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    };
    for call in calls {
        for (at, _) in code.match_indices(&format!(".{call}(")) {
            let rest = code[at + call.len() + 2..].trim_start();
            let end = rest.find([',', ')']).unwrap_or(rest.len());
            let statement = rest[..end].trim();
            if fixed(statement) {
                continue;
            }
            // `let sql = if lock { A } else { B };`: each branch is fixed.
            let bound = code[..at].rfind(&format!("let {statement} = ")).map(|b| {
                let value = &code[b..][code[b..].find('=').unwrap() + 1..];
                let value = value[..value.find(';').unwrap()].trim();
                match value.strip_prefix("if ") {
                    Some(choice) => choice
                        .split('{')
                        .skip(1)
                        .all(|x| fixed(x.split('}').next().unwrap().trim())),
                    None => fixed(value),
                }
            });
            if bound != Some(true) {
                return Some(statement.to_string());
            }
        }
    }
    None
}

/// No value is ever written into SQL: each statement is a text fixed when
/// the service is compiled, and values are its parameters.
#[test]
fn every_statement_is_fixed_and_binds_its_values() {
    let calls = std::cell::Cell::new(0);
    every_service(|at, file, code| {
        if let Some(statement) = unfixed_statement(code) {
            panic!("{at} {file}: a statement made while running: {statement}");
        }
        calls.set(calls.get() + code.matches("db.query").count());
    });
    assert!(calls.get() > 20, "only {} calls seen", calls.get());
    // The check sees what it should.
    for code in [
        "db.query(&format!(\"SELECT {x}\"), &[])",
        "let sql = format!(\"DELETE FROM {t}\"); tx.execute(&sql, &[])",
        "let sql = if a { A } else { &other }; db.query(sql, &[])",
    ] {
        assert!(unfixed_statement(code).is_some(), "{code}");
    }
}

#[test]
fn generation_is_deterministic() {
    let a = generate("model/domain/shop.tuml", "local");
    let b = generate("model/domain/shop.tuml", "local");
    assert_eq!(a.files(), b.files());
}

#[test]
fn the_domain_module_follows_the_model() {
    let out = generate("model/domain/shop.tuml", "local");
    let model = &out.files()["src/model.rs"];
    // The rule, the guard and the effect of `pay`, in Rust.
    assert!(model.contains("let holds = self.total >= Decimal::from(0);"));
    assert!(model.contains("OrderLifecycle::Placed if amount == self.total => {"));
    assert!(model.contains("self.paid_amount = amount;"));
    // Orders have a life cycle: no delete route.
    let api = &out.files()["src/api.rs"];
    assert!(api.contains("customer_delete"));
    assert!(!api.contains("order_delete"));
    // Health is the only route outside the authentication layer.
    let open = api.split(".merge(api)").next().unwrap();
    assert!(
        open.trim_end()
            .ends_with(".route(\"/health\", get(health))")
    );
}

#[test]
fn ordered_queries_sort_in_sql_and_texts_by_their_bytes() {
    let out = generate("model/fixtures/bom.tuml", "local");
    let store = &out.files()["src/store.rs"];
    assert!(
        store.contains(r#"WHERE ("stock" >= $1) ORDER BY "stock" DESC, "id""#),
        "{store}"
    );
    assert!(
        store.contains(r#"SELECT DISTINCT "name" COLLATE "C" FROM "part" ORDER BY 1"#),
        "{store}"
    );
    assert!(
        store.contains(r#"IN (SELECT "id" FROM "reached") ORDER BY "stock", "id""#),
        "{store}"
    );
}

#[test]
fn times_are_jiff_types_only_when_used() {
    let out = generate("model/fixtures/bookings.tuml", "local");
    let cargo = &out.files()["Cargo.toml"];
    assert!(
        cargo.contains(
            "jiff = { version = \"1\", default-features = false, features = [\"serde\", \"std\"] }\n"
        ),
        "{cargo}"
    );
    assert!(
        cargo.contains(
            "tokio-postgres = { version = \"0.7\", features = [\"with-jiff-1\", \"with-uuid-1\"] }"
        ),
        "{cargo}"
    );
    let model = &out.files()["src/model.rs"];
    assert!(model.contains("pub created: jiff::Timestamp,"), "{model}");
    assert!(model.contains("pub day: crate::date::Date,"), "{model}");
    assert!(
        model.contains("pub cancelled: Option<jiff::Timestamp>,"),
        "{model}"
    );
    // The rule: `the end is after the start`.
    assert!(model.contains("self.end > self.start"), "{model}");
    let schema = &out.files()["schema.sql"];
    assert!(
        schema.contains("\"created\" timestamptz NOT NULL"),
        "{schema}"
    );
    assert!(schema.contains("\"day\" date NOT NULL"), "{schema}");
    // A model without times keeps its dependencies.
    let shop = generate("model/domain/shop.tuml", "local");
    assert!(!shop.files()["Cargo.toml"].contains("jiff"));
    assert!(out.files().contains_key("src/date.rs"));
    assert!(!shop.files().contains_key("src/date.rs"));
}

#[test]
fn decimal_ranges_are_checked_exactly_with_their_excluded_bounds() {
    let out = generate("model/fixtures/ratios.tuml", "local");
    let model = &out.files()["src/model.rs"];
    // Both bounds included: a range of exact decimals.
    assert!(
        model.contains(
            "if !(Decimal::new(0, 1)..=Decimal::new(15, 1)).contains(&self.utilisation) {"
        ),
        "{model}"
    );
    // An excluded bound: comparisons, laid out as rustfmt does.
    assert!(
        model.contains(
            "        if self.stiffness_factor <= Decimal::new(0, 0) || self.stiffness_factor > Decimal::new(1, 0)\n        {\n"
        ),
        "{model}"
    );
    assert!(
        model.contains("\"the stiffness factor must be greater than 0 and at most 1\""),
        "{model}"
    );
    assert!(model.contains("\"the damping must be at least 0 and less than 0.2\""));
    // Parameters of events and queries are refused outside their ranges.
    assert!(model.contains("if ratio <= Decimal::new(0, 1) || ratio > Decimal::new(15, 1) {"));
    assert!(model.contains("\"the threshold must be greater than 0 and at most 1.5\""));
    let schema = &out.files()["schema.sql"];
    assert!(
        schema.contains(r#"CHECK ("stiffness_factor" > 0 AND "stiffness_factor" <= 1)"#),
        "{schema}"
    );
    assert!(
        schema.contains(r#"CHECK (0 < ALL ("factors") AND 10 > ALL ("factors"))"#),
        "{schema}"
    );
}

#[test]
fn a_decimal_range_with_one_bound_is_checked_on_that_side_only() {
    let out = generate("model/fixtures/ratios.tuml", "local");
    let model = &out.files()["src/model.rs"];
    assert!(
        model.contains("if self.demand_ratio < Decimal::new(0, 0) {"),
        "{model}"
    );
    assert!(model.contains("\"the demand ratio must be at least 0\""));
    assert!(model.contains("if self.prestress <= Decimal::new(0, 0) {"));
    assert!(model.contains("if self.margin > Decimal::new(1, 0) {"));
    assert!(model.contains("if self.slip >= Decimal::new(5, 1) {"));
    assert!(model.contains("\"the slip must be less than 0.5\""));
    // An event parameter with one bound.
    assert!(
        model.contains("if demand < Decimal::new(0, 0) {"),
        "{model}"
    );
    let schema = &out.files()["schema.sql"];
    for check in [
        r#"CHECK ("demand_ratio" >= 0)"#,
        r#"CHECK ("prestress" > 0)"#,
        r#"CHECK ("margin" <= 1)"#,
        r#"CHECK ("slip" < 0.5)"#,
    ] {
        assert!(schema.contains(check), "{check}\n{schema}");
    }
}

/// An object that belongs to one of two owners (`A Load belongs to a Floor
/// or a Wall.`): two optional keys, exactly one set on every write, before
/// the database's own check.
#[test]
fn an_object_of_one_of_two_owners_names_exactly_one() {
    let out = generate("model/fixtures/site.tuml", "local");
    let model = &out.files()["src/model.rs"];
    assert!(model.contains("pub floor_id: Option<Uuid>,"), "{model}");
    assert!(model.contains("pub wall_id: Option<Uuid>,"), "{model}");
    assert!(
        model.contains("if self.floor_id.is_some() == self.wall_id.is_some() {"),
        "{model}"
    );
    assert!(model.contains("\"a Load belongs to exactly one of a Floor or a Wall\""));
}

/// An object given as a query's parameter (`with wanted (Floor)`) is its id
/// in the query string, compared in SQL with the foreign key of the end; a
/// load without a floor is equal to no floor, and the key's index serves
/// the comparison.
#[test]
fn an_object_parameter_is_compared_with_the_key_of_an_end() {
    let out = generate("model/fixtures/site.tuml", "local");
    let model = &out.files()["src/model.rs"];
    assert!(
        model.contains("pub struct LoadFloorLoads {\n    pub wanted: Uuid,\n}"),
        "{model}"
    );
    let store = &out.files()["src/store.rs"];
    assert!(
        store.contains(
            "FROM \"load\" WHERE (\"load\".\"floor_id\" IS NOT NULL AND \"load\".\"floor_id\" = $1) ORDER BY \"weight\" DESC, \"id\""
        ),
        "{store}"
    );
    let api = &out.files()["src/api.rs"];
    assert!(
        api.contains("Query(params): Query<LoadFloorLoads>,"),
        "{api}"
    );
}

/// A quantifier over the list of an object reached through an association
/// (`there is a member of the members of the team such that …`) is refused
/// by services, with the reason; Firestore stores answer it.
#[test]
fn a_quantifier_over_another_objects_list_is_refused() {
    let text = std::fs::read_to_string(format!("{ROOT}/model/fixtures/workspaces.tuml")).unwrap();
    // Without the queries about a part, refused for their own reason first.
    let text: Vec<&str> = text
        .split("\n\n")
        .filter(|b| !b.contains("revisions noted") && !b.contains("comments in order"))
        .collect();
    let model = qed_model::tuml::parse(&text.join("\n\n")).unwrap();
    let toml = std::fs::read_to_string(format!("{ROOT}/profiles/local.toml")).unwrap();
    let platform = qed_mda::lower(&model, &qed_mda::Profile::parse(&toml).unwrap()).unwrap();
    let refused = RustAxum.generate(
        &Input {
            used: &[],
            model: &model,
            profile: "local",
            platform: Some(&platform),
            cartridges: &["rust-axum".to_string()],
            settings: None,
        },
        &mut Emitter::default(),
    );
    let Err(qed_cartridge_api::CartridgeError::Unsupported { element, reason }) = refused else {
        panic!("not refused");
    };
    assert_eq!(element, "query.visibleProjects");
    assert!(reason.contains("Firestore stores answer it"), "{reason}");
}

/// Where the profile asks for TLS to the database, a connection in clear is
/// refused: the library alone would accept one.
#[test]
fn the_database_is_never_reached_in_clear_where_tls_is_asked() {
    let db = |profile| generate("model/domain/shop.tuml", profile).files()["src/db.rs"].clone();
    assert!(db("cloud").contains("config.ssl_mode(tokio_postgres::config::SslMode::Require);"));
    // The local database is on a network of containers of its own.
    assert!(db("local").contains("tokio_postgres::NoTls"));
}

/// The gate proves the arithmetic of integers with a range; one without may
/// overflow, which a release build would not notice by itself.
#[test]
fn a_release_build_checks_for_overflow() {
    let files = generate("model/domain/shop.tuml", "cloud");
    let manifest = &files.files()["Cargo.toml"];
    let release = manifest.split("[profile.release]").nth(1).unwrap();
    assert!(release.contains("\noverflow-checks = true\n"), "{manifest}");
}

/// Values marked as personal data (step 58): an object prints them as
/// `[redacted]`, a request cannot be printed at all, and the log never holds
/// the detail of a database error, which may quote a row.
#[test]
fn personal_data_is_never_printed() {
    let out = generate("model/fixtures/patients.tuml", "local");
    let model = &out.files()["src/model.rs"];
    for part in [
        "#[derive(Clone, PartialEq, Serialize)]\npub struct Patient {",
        ".field(\"email\", &\"[redacted]\")",
        ".field(\"born\", &\"[redacted]\")",
        ".field(\"risk\", &\"[redacted]\")",
        ".field(\"visits\", &self.visits)",
        "impl std::fmt::Debug for Contact {",
        ".field(\"name\", &\"[redacted]\")",
        "#[derive(Deserialize)]\n#[serde(deny_unknown_fields)]\npub struct NewPatient {",
    ] {
        assert!(model.contains(part), "missing `{part}`:\n{model}");
    }
    let error = &out.files()["src/error.rs"];
    for leak in [".detail()", ".message()", "Backend(e) => e.to_string()"] {
        assert!(!error.contains(leak), "{leak}");
    }
    // Without marks, nothing changes.
    let shop = generate("model/domain/shop.tuml", "local");
    assert!(!shop.files()["src/model.rs"].contains("[redacted]"));
}

/// A query asked with personal data (step 59) takes it in the body of a POST:
/// the address of a request is kept by servers and proxies on its way.
#[test]
fn personal_data_is_never_in_an_address() {
    let out = generate("model/fixtures/contacts.tuml", "local");
    let api = &out.files()["src/api.rs"];
    for part in [
        "\"/api/contacts/queries/contacts-by-email\",\n            post(contact_query_contacts_by_email)",
        "Json(params): Json<ContactContactsByEmail>",
        "\"/api/contacts/queries/contacts-by-country\",\n            get(contact_query_contacts_by_country)",
        "Query(params): Query<ContactContactsByCountry>",
    ] {
        assert!(api.contains(part), "missing `{part}`:\n{api}");
    }
}

/// A secret (step 58): no object, statement or answer outside
/// `src/secret.rs` holds it, whatever else the model asks of its class;
/// `scripts/e2e-secrets.sh` tries the rest on a database.
#[test]
fn a_secret_is_only_in_its_own_file() {
    let out = generate("model/fixtures/patients.tuml", "local");
    let model = &out.files()["src/model.rs"];
    let object = model.split("pub struct Patient {").nth(1).unwrap();
    let object = object.split('}').next().unwrap();
    assert!(!object.contains("access_code"), "{object}");
    assert!(!out.files()["src/store.rs"].contains("access_code"));
    let secret = &out.files()["src/secret.rs"];
    // It has no printed form and is no value of the database.
    assert!(secret.contains("#[derive(Clone, Deserialize)]\npub struct Secret(String);"));
    assert!(!secret.contains("impl ToSql") && !secret.contains("Debug"));
    let schema = &out.files()["schema.sql"];
    assert!(schema.contains("CREATE TABLE \"patient_access_code_secret\" ("));
    let patient = schema.split("CREATE TABLE \"patient\" (").nth(1).unwrap();
    assert!(!patient.split(");").next().unwrap().contains("access_code"));
    let api = &out.files()["src/api.rs"];
    assert!(
        api.contains("\"/api/patients/{id}/access-code/check\""),
        "{api}"
    );
    // A service without secrets has no such file.
    let shop = generate("model/domain/shop.tuml", "local");
    assert!(!shop.files().contains_key("src/secret.rs"));
    assert!(!shop.files()["Cargo.toml"].contains("argon2"));
}

/// Every list is given a page at a time (step 58d): no statement reads all
/// the rows of a class, and asks for one more than a page to know whether
/// another follows.
#[test]
fn lists_are_given_a_page_at_a_time() {
    let out = generate("model/domain/shop.tuml", "local");
    let store = &out.files()["src/store.rs"];
    let lists: Vec<&str> = store
        .lines()
        .filter(|l| {
            l.contains("SELECT") && l.contains("ORDER BY \"id\"") && !l.contains("customer_id\" =")
        })
        .collect();
    assert!(!lists.is_empty());
    for l in lists
        .iter()
        .filter(|l| !l.contains("WHERE") || l.contains("\"id\" > $1"))
    {
        assert!(l.contains("LIMIT 101\"#"), "{l}");
    }
    assert!(out.files()["src/page.rs"].contains("const MOST: usize = 100;"));
}

/// A query in pages goes on from the value and the id its last object had
/// (`scripts/e2e_secrets.py` reads the pages from a database).
#[test]
fn a_query_in_pages_goes_on_from_where_one_ended() {
    let out = generate("model/fixtures/patients.tuml", "local");
    let store = &out.files()["src/store.rs"];
    assert!(
        store.contains(
            "AND (\"visits\" < $2 OR (\"visits\" = $2 AND \"id\" > $3)) ORDER BY \"visits\" DESC, \"id\" LIMIT 4"
        ),
        "{store}"
    );
    // A text is compared by its bytes, in the order as in the place.
    let contacts = generate("model/fixtures/contacts.tuml", "local");
    let store = &contacts.files()["src/store.rs"];
    assert!(
        store.contains("WHERE (\"country\" COLLATE \"C\" > $1 OR"),
        "{store}"
    );
    // Without one, the service has no place to read.
    let shop = generate("model/domain/shop.tuml", "local");
    assert!(!shop.files()["src/page.rs"].contains("Place"));
}

/// The place of a page is in an address: it never holds personal data.
#[test]
fn pages_are_not_ordered_by_personal_data() {
    let text = "Model M, version 1.\n\nA Box has:\n  - email: email address\n\nQuery boxes in order:\n  each Box, ordered by the email, in pages of at most 5.\n";
    let model = qed_model::tuml::parse(text).unwrap();
    let toml = std::fs::read_to_string(format!("{ROOT}/profiles/local.toml")).unwrap();
    let platform = qed_mda::lower(&model, &qed_mda::Profile::parse(&toml).unwrap()).unwrap();
    let refused = RustAxum.generate(
        &Input {
            used: &[],
            model: &model,
            profile: "local",
            platform: Some(&platform),
            cartridges: &["rust-axum".to_string()],
            settings: None,
        },
        &mut Emitter::default(),
    );
    let Err(qed_cartridge_api::CartridgeError::Unsupported { element, reason }) = refused else {
        panic!("not refused");
    };
    assert_eq!(element, "query.boxesInOrder");
    assert!(reason.contains("personal data"), "{reason}");
}

/// An event may be called as a handler every object has (`read`, `create`) or
/// as a query's: no two functions of a module have one name.
#[test]
fn events_called_as_handlers_have_names_of_their_own() {
    let out = generate("model/fixtures/handlers.tuml", "local");
    let api = &out.files()["src/api.rs"];
    let mut names: Vec<&str> = api
        .lines()
        .filter_map(|l| l.split_once("async fn ")?.1.split(['(', '<']).next())
        .collect();
    assert!(names.contains(&"sensor_read") && names.contains(&"sensor_on_read"));
    let all = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all, "{names:?}");
}
