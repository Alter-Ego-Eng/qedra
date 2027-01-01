//! The application generated for the example is the committed one; what an
//! application gets wrong is refused where it is, each check with a model that
//! breaks it; and no text of a model becomes code. That the page works is
//! tested in a browser by `scripts/check-web-app.sh`.

use std::path::Path;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_web_app::WebApp;
use qed_mda::Profile;
use qed_model::ir::Model;
use qed_model::tuml;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap()
}

/// The application `planner` over the data `plans`, with the models it uses.
fn composed(planner: &str, plans: &str, tokens: Option<&str>) -> Model {
    let own = tuml::parse(&read("model/self/application.tuml")).unwrap();
    let mut used = vec![own, tuml::parse(plans).unwrap()];
    if let Some(tokens) = tokens {
        let design = tuml::parse(&read("model/fixtures/design.tuml")).unwrap();
        used.push(tuml::parse_with(tokens, std::slice::from_ref(&design)).unwrap());
        used.push(design);
    }
    let model = tuml::parse_with(planner, &used).unwrap_or_else(|e| panic!("{e}"));
    tuml::workspace::compose(&model, &used)
}

fn run(model: &Model) -> Result<Emitter, CartridgeError> {
    let profile = Profile::parse(&read("profiles/web.toml")).unwrap();
    let mut out = Emitter::default();
    WebApp.run(
        &Input {
            used: &[],
            model,
            profile: "web",
            platform: None,
            cartridges: &["web-app".to_string()],
            settings: Some(&profile),
        },
        &mut out,
    )?;
    Ok(out)
}

fn example() -> (String, String) {
    (
        read("model/fixtures/application/house-planner.tuml"),
        read("model/fixtures/application/house-plans.tuml"),
    )
}

#[test]
fn the_example_is_as_committed() {
    let (planner, plans) = example();
    let out = run(&composed(&planner, &plans, None)).unwrap();
    let base = root().join("generated/web/house_planner/web-app");
    for (path, body) in out.files() {
        let committed = std::fs::read_to_string(base.join(path)).unwrap_or_default();
        assert!(committed == *body, "{path} differs: qed gen web records it");
    }
}

/// Each change of the example, and what is said of it.
#[test]
fn what_an_application_gets_wrong_is_refused() {
    let (planner, plans) = example();
    for (from, to, said) in [
        (
            "flow: \"Visit\"",
            "flow: \"Room\"",
            "is no class with a state machine",
        ),
        (
            "state: \"Choosing\"",
            "state: \"Browsing\"",
            "the flow has no state `Browsing`",
        ),
        (
            "state: \"Choosing\"",
            "state: \"Browsing\"",
            "no screen is for this state",
        ),
        (
            "state: \"Choosing\"",
            "state: \"Editing\"",
            "two screens are for one state",
        ),
        (
            "opens: \"open plan\"",
            "opens: \"open it\"",
            "nothing follows `open it` here",
        ),
        (
            "  - opens: \"open plan\"\n",
            "",
            "nothing on the screen makes `open plan` happen",
        ),
        (
            "answers: \"PlanList\"",
            "answers: \"PlansList\"",
            "`PlansList` is no class of the model",
        ),
        (
            "person name: \"person\"",
            "person name: \"name\"",
            "`name`, which is no value of who is signed in",
        ),
        (
            "reason: \"reason\"\n  - called",
            "reason: \"why\"\n  - called",
            "`why`, which is no value of what its command is sent in",
        ),
        (
            "command: \"change\"",
            "command: \"reason\"",
            "are no closed set",
        ),
        (
            "touched: \"touched\"",
            "touched: \"last touched\"",
            "`last touched`, which is no value of a version",
        ),
        (
            "  - list: \"rooms\"\n  - label",
            "  - list: \"room\"\n  - label",
            "`room` is no list of objects of a version",
        ),
        (
            "value: \"floor\"",
            "value: \"storey\"",
            "`storey`, which is no value of an element",
        ),
        (
            "list: \"floors\"",
            "list: \"storeys\"",
            "`storeys` is no list of objects of a version",
        ),
        (
            "shown: \"shown\"",
            "shown: \"seen\"",
            "is no value of a group",
        ),
        (
            "groupings: Uses\n  - naming",
            "groupings: Nothing\n  - naming",
            "by a grouping that is not one of theirs",
        ),
        (
            "path: \"/plans/{plan}/version\"",
            "path: \"/plans/{id}/version\"",
            "`{id}` in its path is no single value of what it takes",
        ),
        (
            "path: \"/plans/{plan}/version\"",
            "path: \"/plans/{plan/version\"",
            "has a `{` alone",
        ),
        (
            "  - path: \"/plans/{plan}/changes\"\n",
            "  - path: \"/plans/{plan}/changes\"\n  - reading: true\n",
            "an address has no place for a list or an object: `change`",
        ),
        (
            "  - path: \"/plans/undo\"\n",
            "  - path: \"/plans/undo\"\n  - reading: true\n",
            "an operation that changes it is said to be only `reading`",
        ),
        ("  - roles for: \"team\"\n", "", "write both, or neither"),
        (
            "actor: \"Drafter\"",
            "actor: \"Owner\"",
            "no actor of the model is called `Owner`",
        ),
        (
            "locked: \"locked\"",
            "locked: \"shut\"",
            "`shut`, which is no value of a version",
        ),
        (
            "done: \"done\"",
            "done: \"what\"",
            "`what`, which is no value of what a change answers",
        ),
        (
            "  - value: \"stage\"\n  - among: \"Drawing\"",
            "  - value: \"phase\"\n  - among: \"Drawing\"",
            "`phase`, which is no value of a version",
        ),
        (
            "element: \"Use.Bath\"",
            "element: \"Use.Cellar\"",
            "`Use.Cellar` is nothing the page has a word for",
        ),
        (
            "shows: \"no. {0}\"",
            "shows: \"no. {1}\"",
            "write `{0}` where the value goes",
        ),
        (
            "says: \"cm\"",
            "says: \"cm\"\n  - shows: \"{0} cm\"",
            "this is none",
        ),
        (
            "differences: \"width\" and \"use\"",
            "differences: \"width\" and \"colour\"",
            "`colour`, which is no value of an element",
        ),
        (
            "telling: \"use\"",
            "telling: \"kind\"",
            "`kind`, which is no value of an element",
        ),
        (
            "  - telling: \"use\"\n",
            "",
            "write both, with `elements`, or neither",
        ),
        (
            "  - telling: \"use\"\n  - fits: \"Living\", \"Kitchen\", \"Bedroom\" and",
            "  - telling: \"height\"\n  - fits: \"Living\", \"Kitchen\", \"Bedroom\" and",
            "`height`, which is no value of an element",
        ),
        (
            "  - elements: Rooms\n  - telling: \"use\"\n  - fits: \"Living\", \"Kitchen\", \"Bedroom\" and",
            "  - elements: Rooms\n  - fits: \"Living\", \"Kitchen\", \"Bedroom\" and",
            "those that may be ticked: write both, or neither",
        ),
        (
            "  - button: \"Keep\"\n  - picks: WarmRooms",
            "  - button: \"Keep\"",
            "a list of elements needs a `SettingsPick`",
        ),
        (
            "  - refusal field: \"field\"\n",
            "  - refusal field: \"field\"\n  - keys: ByName\n\nThe WireKey ByName has:\n  - element: \"Plans.plans\"\n  - value: \"PlanEntry.nothing\"\n",
            "`Plans.plans` is no list of objects in which `PlanEntry.nothing` is a text",
        ),
        (
            "list: \"materials\"",
            "list: \"stones\"",
            "`stones` is no list of objects in what it loads",
        ),
        (
            "key: \"name\"\n  - saves",
            "key: \"called\"\n  - saves",
            "`called`, which is no value of an entry",
        ),
        (
            "entry: \"material\"",
            "entry: \"stone\"",
            "`stone`, which is no value of what it saves takes",
        ),
        (
            "values: \"conductivity\" and \"density\"",
            "values: \"conductivity\" and \"material\"",
            "`material`, which is no value of an entry",
        ),
        (
            "view: Figures\n",
            "view: SheetToTake\n",
            "none of the same screen that is asked with every version",
        ),
        (
            "list: \"questions\"",
            "list: \"answers\"",
            "`answers` is no list of objects of that answer",
        ),
        (
            "value: \"about\"",
            "value: \"subject\"",
            "`subject`, which is no value of an object of that list",
        ),
        (
            "inside: \"layers\"",
            "inside: \"sheets\"",
            "`sheets`, which is no value of an entry",
        ),
        (
            "inside: \"layers\"",
            "inside: \"wall\"",
            "`wall` is no list of objects of an entry",
        ),
        (
            "destination: \"target\"",
            "destination: \"goal\"",
            "`goal`, which is no value of what it `moves` with takes",
        ),
        (
            "values: \"name\", \"thickness\" and \"conductivity\"",
            "values: \"name\" and \"weight\"",
            "`weight`, which is no value of what an entry holds",
        ),
        (
            "  - entry: \"wall\"",
            "  - entry: \"name\"",
            "what it `removes` with takes",
        ),
        (
            "value: \"warm rooms\"",
            "value: \"weather\"",
            "no control writes `warm rooms` yet",
        ),
        (
            "\"inside\", \"weather\", \"cooled\" and \"warm rooms\"",
            "\"inside\", \"weather\" and \"cooled\"",
            "`warm rooms` of its picks is none of its `values`",
        ),
        (
            "\"left out\" and \"terms\"",
            "\"left out\" and \"price\"",
            "`price`, which is no value of a version",
        ),
        (
            "more: \"more\"",
            "more: \"older\"",
            "`older`, which is no value of what it loads",
        ),
        (
            "middle: HouseModel, Drawing",
            "middle: AddressForm, Drawing",
            "one of its components",
        ),
        (
            "columns: \"name\", \"use\"",
            "columns: \"name\", \"height\"",
            "`height`, which is no value of an element",
        ),
        (
            "columns: \"name\", \"team\"",
            "columns: \"title\", \"team\"",
            "`title`, which is no value of a row",
        ),
        (
            "command: \"RenameRoom\"",
            "command: \"Room\"",
            "`Room` is no command of the document",
        ),
        (
            "  - about: \"room\"\n  - elements: Rooms\n  - button: \"Widen\"",
            "  - button: \"Widen\"",
            "no control writes `room` yet",
        ),
        ("  - button: \"Widen\"", "  - button: \"Widen\"", ""),
        (
            "  - document: Plan\n  - components",
            "  - components",
            "its screen has none",
        ),
        (
            "  - roles: \"may\"\n",
            "",
            "the service does not say what somebody is",
        ),
        (
            "seen by: \"Drafter\"",
            "seen by: \"Owner\"",
            "no actor of the model is called `Owner`",
        ),
        ("  - selection: \"selected\"\n", "", ""),
        (
            "shows: \"rooms\"",
            "shows: \"touched\"",
            "is no value of the component's inputs",
        ),
        (
            "  - ignores: \"RoomPointed\"\n",
            "",
            "nothing says what follows the event `RoomPointed`",
        ),
        (
            "selects: \"RoomsPicked\"",
            "selects: \"RoomPicked\"",
            "an event that the component does not have",
        ),
        (
            "offers: \"ShowEverything\"",
            "offers: \"ShowAll\"",
            "one of `offers` is none",
        ),
        (
            "meaning: \"meaning\"",
            "meaning: \"sense\"",
            "`sense`, which is no value of what it answers",
        ),
        (
            "values: \"why\"",
            "values: \"reason\"",
            "`reason`, which is no value of what it loads",
        ),
        (
            "  - condition: \"kept\"\n  - instead",
            "  - condition: \"heating\"\n  - instead",
            "`heating`, which is no value beside it, or of the row, that is true or false",
        ),
        (
            "  - condition: \"kept\"\n  - instead",
            "  - instead",
            "where its `condition` is false: write both",
        ),
        (
            "per: \"area\"\n  - condition: \"kept\"",
            "per: \"area\"\n  - condition: \"warm\"",
            "`warm`, which is no value beside it, or of the row, that is true or false",
        ),
        (
            "closing: \"assumptions\"",
            "closing: \"why\"",
            "is no list of text",
        ),
        (
            "file: \"address\"",
            "file: \"place\"",
            "`place`, which is no value of what it loads",
        ),
        (
            "asks: \"paper\"",
            "asks: \"ink\"",
            "`ink`, which is no value of what it loads takes",
        ),
        (
            "asks: \"paper\"",
            "asks: \"plan\"",
            "no control writes `plan` yet",
        ),
        (
            "  - button: \"Draw it\"\n",
            "",
            "has no `button` to send them with",
        ),
        (
            "  - button: \"Draw it\"\n",
            "  - button: \"Draw it\"\n  - notes: BeingReckoned\n",
            "so no note of it `asks again`",
        ),
        (
            "holds: \"assumptions\"",
            "holds: \"guesses\"",
            "`guesses`, which is no value of what it loads",
        ),
        (
            "given: \"assumptions\"",
            "given: \"guesses\"",
            "`guesses`, which is no value of what it saves takes",
        ),
        (
            "told: \"done\"",
            "told: \"said\"",
            "`said`, which is no value of what saving answers",
        ),
        (
            "values: \"inside\", \"weather\", \"cooled\" and \"warm rooms\"",
            "values: \"inside\" and \"outside\"",
            "`outside`, which is no value of the object `given`",
        ),
        (
            "value: \"state\"\n  - among: \"Reckoning\"",
            "value: \"stage\"\n  - among: \"Reckoning\"",
            "`stage`, which is no value of what it loads",
        ),
        (
            "loads: ReadFigures",
            "loads: ListVersions",
            "which is no value of what it loads",
        ),
        (
            "/plans/{plan}/figures\"\n  - reading: true\n  - accepts: \"OpenRequest\"",
            "/figures\"\n  - reading: true\n  - accepts: \"AddressRequest\"",
            "what it loads takes no value that says which document",
        ),
        (
            "inside: \"change\"\n  - list",
            "inside: \"why\"\n  - list",
            "OfTheChange: its `inside` or its `list` is no object",
        ),
        (
            "list: \"rooms\"\n  - columns: NameOfRoom",
            "list: \"halls\"\n  - columns: NameOfRoom",
            "ByRoom: its `inside` or its `list` is no object",
        ),
        (
            "RemarkOfRoom\n  - elements: Rooms",
            "RemarkOfRoom\n  - elements: Rooms\n  - key: \"number\"",
            "its key, `number`, is no value of a row",
        ),
        (
            "value: \"earlier\"",
            "value: \"before all\"",
            "`before all` is no value of a row",
        ),
        (
            "value: \"earlier\"",
            "value: \"earlier\"\n  - decimals: 1",
            "`earlier` is no decimal",
        ),
        (
            "inside: \"warmth\"",
            "inside: \"name\"",
            "`heating` is no value of a row",
        ),
        (
            "per: \"area\"",
            "per: \"floor\"",
            "`floor` is no number of a row",
        ),
        (
            "table: ByRoom\n  - inside: \"warmth\"\n  - value: \"heating\"\n  - per",
            "table: WholeHouse\n  - value: \"heating\"\n  - per",
            "there is nothing to colour",
        ),
        (
            "coloured: \"painted\"",
            "coloured: \"selected\"",
            "is no list of objects with an `element` and its `colour`",
        ),
    ] {
        assert!(planner.contains(from), "the example has no {from}");
        let model = composed(&planner.replace(from, to), &plans, None);
        match run(&model) {
            Ok(_) => assert_eq!(said, "", "{from} -> {to} is accepted"),
            Err(e) => {
                let e = e.to_string();
                assert!(!said.is_empty() && e.contains(said), "{from} -> {to}: {e}");
            }
        }
    }
    // A command that no form gives, and none in words.
    let without = planner.replace(
        "Rename, Widen, ChangeUse, InWords, ReckonedWith, MadeOf, LayersOf, SheetToTake and Versions",
        "Rename, Widen and Versions",
    );
    let e = run(&composed(&without, &plans, None))
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("UseRooms: nothing on the screens gives this command"),
        "{e}"
    );
    // A model of data alone.
    let e = run(&tuml::parse(&plans).unwrap()).unwrap_err().to_string();
    assert!(e.contains("it has no application"), "{e}");
}

/// A required input of a component that nothing gives.
#[test]
fn an_input_without_a_value_is_refused() {
    let (planner, plans) = example();
    let plans = plans.replace(
        "A PlanViewInputs has:\n> What a view of a plan is given: the drawing, and the model of the house.\n",
        "A PlanViewInputs has:\n> What a view of a plan is given: the drawing, and the model of the house.\n  - scale: integer from 1 to 100\n",
    );
    let e = run(&composed(&planner, &plans, None))
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("the component is not given its input `scale`"),
        "{e}"
    );
}

/// The policy of the page has nothing loose in it, and allows workers only to
/// an application that says it has some.
#[test]
fn the_policy_is_strict() {
    let (planner, plans) = example();
    let page = |planner: &str| {
        let out = run(&composed(planner, &plans, None)).unwrap();
        (
            out.files()["index.html"].clone(),
            out.files()["headers.json"].clone(),
        )
    };
    let (html, headers) = page(&planner);
    for loose in ["unsafe", "*", "http", "blob:", "data:"] {
        let policy = html.split("content=\"default-src").nth(1).unwrap();
        let policy = policy.split('"').next().unwrap();
        assert!(!policy.contains(loose), "{loose}: {policy}");
    }
    assert!(headers.contains("frame-ancestors 'none'"));
    // One of its components starts a worker, by the page's one policy.
    assert!(html.contains("worker-src 'self'"));
    assert!(headers.contains("trusted-types application-worker"));
    let without = page(&planner.replace("  - workers: true\n", "")).0;
    assert!(!without.contains("worker-src"));
    assert!(without.contains("trusted-types 'none'"));
}

/// The files may be served under a path, and no other text gets there.
#[test]
fn the_files_have_a_path() {
    let (planner, plans) = example();
    let model = composed(&planner, &plans, None);
    let built = |at: &str| {
        let profile = format!("{}\nserved_at = \"{at}\"\n", read("profiles/web.toml"));
        let profile = Profile::parse(&profile).unwrap();
        let mut out = Emitter::default();
        let input = Input {
            used: &[],
            model: &model,
            profile: "web",
            platform: None,
            cartridges: &["web-app".to_string()],
            settings: Some(&profile),
        };
        WebApp
            .run(&input, &mut out)
            .map(|()| out.files()["vite.config.ts"].clone())
    };
    assert!(built("/plans/").unwrap().contains("base: \"/plans/\","));
    for wrong in ["plans/", "/plans", "//plans/", "https://a.b/", "/a b/"] {
        let e = built(wrong).unwrap_err().to_string();
        assert!(e.contains("write a path of letters"), "{wrong}: {e}");
    }
}

/// Tokens of the model replace ours, and a pair the page draws that nobody
/// checked is refused, as is a value that is no value.
#[test]
fn tokens_come_from_the_model() {
    let (planner, plans) = example();
    let tokens = read("model/fixtures/application/page-tokens.tuml");
    let used = planner.replace(
        "Application and HousePlans",
        "Application, HousePlans and PageTokens",
    );
    let css = |tokens: &str| {
        run(&composed(&used, &plans, Some(tokens))).map(|o| o.files()["src/tokens.css"].clone())
    };
    let ours = run(&composed(&planner, &plans, None)).unwrap();
    assert_eq!(css(&tokens).unwrap(), ours.files()["src/tokens.css"]);
    let other = css(&tokens.replace("#1d4ed8", "#1e40af")).unwrap();
    assert!(other.contains("--color-accent: #1e40af;"), "{other}");
    let evil = css(&tokens.replace("\"0.5rem\"", "\"0; } body { display: none\""));
    let e = evil.unwrap_err().to_string();
    assert!(e.contains("it needs a colour, a length"), "{e}");
    let at = tokens.find("The ContrastPair ").unwrap();
    let end = at + tokens[at..].find("\n\n").unwrap();
    let fewer = format!("{}{}", &tokens[..at], tokens[end..].trim_start());
    let e = css(&fewer).unwrap_err().to_string();
    assert!(
        e.contains("whose contrast its tokens do not declare"),
        "{e}"
    );
}

/// No word of the model leaves the text or the comment it is in.
#[test]
fn words_never_become_code() {
    let (planner, plans) = example();
    let evil = "</script>*/ `${alert(1)}` \\\" {{ <b>";
    let planner = planner
        .replace("title: \"House plans\"", &format!("title: \"{evil}\""))
        .replace("title: \"Rooms\"", &format!("title: \"{evil}\""));
    let out = run(&composed(&planner, &plans, None)).unwrap();
    assert!(!out.files()["index.html"].contains("</script>*/"));
    let code = &out.files()["src/application.ts"];
    let first = code.split("*/").next().unwrap();
    assert!(
        first.contains("Generated by qed"),
        "the comment is closed: {first}"
    );
    // The pages of `package.json` are still JSON.
    let json: serde_json::Value = serde_json::from_str(&out.files()["package.json"]).unwrap();
    assert!(json["description"].as_str().unwrap().contains("</script>"));
}
