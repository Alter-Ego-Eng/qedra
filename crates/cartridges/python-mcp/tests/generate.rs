//! The `python-mcp` cartridge: deterministic output matching the committed
//! files, the input schema of each tool, the profile's bindings, and what it
//! refuses. `scripts/check-mcp.sh` imports the server and lists its tools.

use std::path::Path;

use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input};
use qed_cartridge_python_mcp::PythonMcp;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
}

fn profile(text: &str) -> qed_mda::Profile {
    qed_mda::Profile::parse(text).unwrap()
}

fn shipped() -> qed_mda::Profile {
    profile(&std::fs::read_to_string(root().join("profiles/mcp.toml")).unwrap())
}

fn generate_with(
    text: &str,
    settings: Option<&qed_mda::Profile>,
) -> Result<Emitter, CartridgeError> {
    // As `qed gen` gives it: lowered.
    let model = qed_model::lowering::lower(&qed_model::tuml::parse(text).unwrap());
    let mut out = Emitter::default();
    PythonMcp.generate(
        &Input {
            used: &[],
            model: &model,
            profile: "mcp",
            platform: None,
            cartridges: &["python-mcp".to_string()],
            settings,
        },
        &mut out,
    )?;
    Ok(out)
}

/// Whether the Python holds this, however it is laid out (`layout.rs` tests
/// the layout): without spaces, round brackets, last commas and splits of
/// long texts.
fn holds(python: &str, wanted: &str) -> bool {
    let bare = |text: &str| {
        let text: String = text.split_whitespace().collect();
        text.replace(",)", ")")
            .replace(['(', ')'], "")
            .replace(",]", "]")
            .replace(",}", "}")
            .replace("\"\"", "")
    };
    bare(python).contains(bare(wanted).trim_end_matches(','))
}

fn calculator() -> String {
    std::fs::read_to_string(root().join("model/fixtures/calculator.tuml")).unwrap()
}

#[test]
fn output_is_deterministic_and_committed() {
    let p = shipped();
    let a = generate_with(&calculator(), Some(&p)).unwrap();
    assert_eq!(
        a.files(),
        generate_with(&calculator(), Some(&p)).unwrap().files()
    );
    assert_eq!(
        a.files().keys().collect::<Vec<_>>(),
        [
            ".gitignore",
            "calculator_mcp/__init__.py",
            "calculator_mcp/__main__.py",
            "calculator_mcp/contract.py",
            "calculator_mcp/routing.py",
            "calculator_mcp/server.py",
            "calculator_mcp/tools.py",
            "pyproject.toml"
        ]
    );
    let bless = std::env::var_os("QED_BLESS").is_some();
    for (name, body) in a.files() {
        let path = root().join(format!("generated/mcp/calculator/python-mcp/{name}"));
        if bless {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();
            continue;
        }
        let committed = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            &committed,
            body,
            "{} is stale: run `qed gen mcp --model model/fixtures/calculator.tuml`",
            path.display()
        );
    }
}

#[test]
fn parameters_carry_ranges_units_and_descriptions() {
    let out = generate_with(&calculator(), Some(&shipped())).unwrap();
    let server = &out.files()["calculator_mcp/server.py"];
    // A measure with decimals: a number in its unit, bounds as written.
    assert!(
        holds(
            server,
            "    width: Annotated[float, Field(ge=0.1, le=100, description=\"Width: from 0.1 to 100, with at most 2 decimals, in metres.\", json_schema_extra={\"x-unit\": \"metres\"})],"
        ),
        "{server}"
    );
    // A list: the size of the list, and each value's range.
    assert!(
        holds(
            server,
            "    loads: Annotated[list[Annotated[int, Field(ge=0, le=50000)]], Field(max_length=8, description=\"Loads: a list of at most 8 values, each from 0 to 50000, in newtons.\""
        ),
        "{server}"
    );
    // An enumeration, with its description; a text, with its length.
    assert!(
        holds(
            server,
            "    rounding: Annotated[Literal[\"Down\", \"Nearest\", \"Up\"], Field(description=\"Rounding: how a label rounds its value; one of Down, Nearest, Up.\")],"
        ),
        "{server}"
    );
    assert!(
        holds(server, "    prefix: Annotated[str, Field(max_length=12, "),
        "{server}"
    );
    // The option of the profile, and the wrapper around every tool.
    assert!(
        holds(
            server,
            "    detail: Annotated[Literal[\"brief\", \"full\"], Field(description=\"How much the answer says: brief or full.\")] = \"brief\","
        ),
        "{server}"
    );
    assert!(
        holds(
            server,
            "import calculator_library as library\nimport calculator_wrapper as wrapper\n"
        ),
        "{server}"
    );
    assert!(
        holds(
            server,
            "    return wrapper.around(tool, arguments, options, call)\n"
        ),
        "{server}"
    );
    assert!(
        holds(
            server,
            "    return _run(\"filling_time\", {\"volume\": volume, \"flow\": flow}, {\"detail\": detail})\n"
        ),
        "{server}"
    );
    let tools = &out.files()["calculator_mcp/tools.py"];
    // The profile's names of the library, and the effect of a tool.
    assert!(
        holds(tools, "        function=\"time_to_fill\",\n"),
        "{tools}"
    );
    assert!(
        holds(tools, "                keyword=\"flow_rate\",\n"),
        "{tools}"
    );
    assert!(holds(tools, "        effect=\"writer\",\n"), "{tools}");
    assert!(holds(tools, "        refuses=True,\n"), "{tools}");
    assert!(
        holds(tools, "        title=\"Rectangle area\",\n"),
        "{tools}"
    );
}

#[test]
fn without_a_wrapper_the_library_is_called_directly() {
    let p = profile("name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"calc\"\n");
    let out = generate_with(&calculator(), Some(&p)).unwrap();
    let server = &out.files()["calculator_mcp/server.py"];
    assert!(!holds(server, "as wrapper"), "{server}");
    assert!(holds(server, "    return call(arguments)\n"), "{server}");
    // No context: the library gets its parameters only.
    assert!(!holds(server, "make_context"), "{server}");
    assert!(
        holds(server, "    call = contract.Call(tool, library)\n"),
        "{server}"
    );
    // Without a wrapper the tool gives the library's result: its type.
    assert!(
        holds(
            server,
            ") -> float:\n    result: float = _run(\"rectangle_area\""
        ),
        "{server}"
    );
    let routing = &out.files()["calculator_mcp/routing.py"];
    assert!(
        holds(routing, "SETS: dict[str, tuple[str, ...]] = {}\n"),
        "{routing}"
    );
    assert!(
        holds(routing, "    \"mean_load\": \"gateway\",\n"),
        "{routing}"
    );
    assert!(holds(server, "SERVER = \"Calculator\"\n"), "{server}");
}

fn refusal(text: &str, settings: &str) -> String {
    let p = profile(&format!(
        "name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"calc\"\n{settings}"
    ));
    match generate_with(text, Some(&p)) {
        Err(CartridgeError::Unsupported { reason, .. }) => reason,
        // The transformation's: every one, `element: reason` a line.
        Err(CartridgeError::Transformation(reasons)) => reasons,
        other => panic!(
            "expected a refusal, got {:?}",
            other.map(|e| e.files().len())
        ),
    }
}

#[test]
fn what_json_cannot_bound_is_refused() {
    let m = |op: &str| format!("Model M, version 1.\n\n{op}\n");
    let r = refusal(
        &m("Operation total with amount (decimal) gives integer from 0 to 9.\n> The total."),
        "",
    );
    assert!(r.contains("needs a range"), "{r}");
    let r = refusal(
        &m("Operation total with amount (integer from 0 to 9) gives integer from 0 to 9."),
        "",
    );
    assert!(r.contains("needs a description"), "{r}");
    let r = refusal(
        &m(
            "Operation total with amount (integer from 0 to 9) gives integer from 0 to 9.\n> The total.",
        ),
        "\n[mcp.tools.totl]\neffect = \"writer\"\n",
    );
    assert!(r.contains("`totl`") && r.contains("tools: total"), "{r}");
    let r = refusal(
        "Model M, version 1.\n\nA Box has:\n  - lit: boolean, initially true\n",
        "",
    );
    assert!(r.contains("no operation to serve"), "{r}");
    let p = profile("name = \"mcp\"\ncartridges = [\"python-mcp\"]\n");
    assert!(matches!(
        generate_with(&calculator(), Some(&p)),
        Err(CartridgeError::Unsupported { .. })
    ));
}

/// Every problem of a model and its profile is reported at once, each with
/// its element.
#[test]
fn every_refusal_is_reported() {
    let r = refusal(
        "Model M, version 1.\n\nOperation total with amount (decimal) and note (text) gives integer from 0 to 9.\n> The total.\n\nOperation count gives integer from 0 to 9.\n",
        "worker_tools = [\"solve\"]\n",
    );
    let wanted = [
        "total: the parameter `amount`: a number a tool takes or gives needs a range",
        "total: the parameter `note`: a text a tool takes or gives needs a length",
        "count: a tool needs a description",
        "M: `worker_tools` names the tool `solve`, which the model does not have; tools: count, total",
    ];
    for w in wanted {
        assert!(r.lines().any(|l| l.starts_with(w)), "{w}\n{r}");
    }
    assert_eq!(r.lines().count(), wanted.len(), "{r}");
}

#[test]
fn reserved_words_of_python_are_escaped() {
    let out = generate_with(
        "Model M, version 1.\n\nOperation pass with lambda (integer from 0 to 9) gives integer from 0 to 9.\n> Passes the value.\n",
        Some(&profile("name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"calc\"\n")),
    )
    .unwrap();
    let server = &out.files()["m_mcp/server.py"];
    assert!(
        holds(server, "def _tool_pass_(\n    lambda_: Annotated[int"),
        "{server}"
    );
}

#[test]
fn the_context_reaches_the_library_and_the_wrapper() {
    let out = generate_with(&calculator(), Some(&shipped())).unwrap();
    let server = &out.files()["calculator_mcp/server.py"];
    assert!(
        holds(
            server,
            "from calculator_context import workspace as make_context\n"
        ),
        "{server}"
    );
    assert!(
        holds(
            server,
            "    tool = TOOLS[name]\n    call = contract.Call(tool, library, make_context(tool), \"workspace\")\n    return wrapper.around(tool, arguments, options, call)\n"
        ),
        "{server}"
    );
    // With a wrapper, what a tool gives is the wrapper's.
    assert!(
        holds(server, ") -> Any:\n    return _run(\"last_level\""),
        "{server}"
    );
    assert!(
        holds(server, "            structured_output=False,\n"),
        "{server}"
    );
    let contract = &out.files()["calculator_mcp/contract.py"];
    assert!(!holds(contract, "import mcp") && !holds(contract, "from mcp"));
    assert!(holds(contract, "class Call:"), "{contract}");
}

#[test]
fn sets_routes_and_optional_results() {
    let out = generate_with(&calculator(), Some(&shipped())).unwrap();
    let routing = &out.files()["calculator_mcp/routing.py"];
    assert!(
        !routing.contains("\nimport ") && !routing.contains("\nfrom "),
        "{routing}"
    );
    assert!(
        holds(routing, "    \"mean_load\": \"worker\",\n"),
        "{routing}"
    );
    assert!(holds(routing, "    \"label\": \"gateway\",\n"), "{routing}");
    assert!(
        holds(
            routing,
            "    \"core\": (\n        \"rectangle_area\",\n        \"filling_time\",\n        \"label\",\n    ),\n"
        ),
        "{routing}"
    );
    let tools = &out.files()["calculator_mcp/tools.py"];
    assert!(holds(tools, "        runs=\"worker\",\n"), "{tools}");
    assert!(holds(tools, "            optional=True,\n"), "{tools}");
    let server = &out.files()["calculator_mcp/server.py"];
    assert!(
        holds(server, "def server_of(tool_set: str) -> FastMCP:"),
        "{server}"
    );
    // Without a wrapper, an optional result is `T | None` in the signature.
    let p = profile(
        "name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"calc\"\n\n[mcp.tools.last_level]\noptional_result = true\n",
    );
    let out = generate_with(&calculator(), Some(&p)).unwrap();
    let server = &out.files()["calculator_mcp/server.py"];
    assert!(
        holds(
            server,
            ") -> int | None:\n    result: int | None = _run(\"last_level\""
        ),
        "{server}"
    );
}

#[test]
fn unknown_sets_tools_and_contexts_are_refused() {
    let r = refusal(
        &calculator(),
        "\n[mcp.sets]\ncore = [\"label\", \"lable\"]\n",
    );
    assert!(
        r.contains("tool set `core`") && r.contains("`lable`") && r.contains("tools: filling_time"),
        "{r}"
    );
    let r = refusal(
        &calculator(),
        "\n[mcp.sets]\ncore = [\"label\", \"label\"]\n",
    );
    assert!(r.contains("twice"), "{r}");
    let r = refusal(&calculator(), "\n[mcp.sets]\nnone = []\n");
    assert!(r.contains("has no tools"), "{r}");
    let r = refusal(&calculator(), "\n[mcp.sets]\n\"core set\" = [\"label\"]\n");
    assert!(r.contains("not a Python name"), "{r}");
    let r = refusal(&calculator(), "worker_tools = [\"solve\"]\n");
    assert!(r.contains("`worker_tools`") && r.contains("`solve`"), "{r}");
    let r = refusal(&calculator(), "context = \"workspace\"\n");
    assert!(r.contains("module:function"), "{r}");
    let r = refusal(&calculator(), "context_keyword = \"ws\"\n");
    assert!(r.contains("name the factory too"), "{r}");
    let r = refusal(
        &calculator(),
        "context = \"app:current\"\ncontext_keyword = \"tank\"\n",
    );
    assert!(
        r.contains("`tank`") && r.contains("keyword of the context"),
        "{r}"
    );
}

#[test]
fn formats_lengths_and_list_minimums_are_checked() {
    let out = generate_with(
        "Model Runs, version 1.\n\nA RunId is text written as an uppercase letter then \"-\" then 2 digits.\n> A run of the bench.\n\nOperation start with run (text of at most 4 characters written as a RunId) and title (text of at least 3 and at most 40 characters) and checksum (text of exactly 64 characters) and cases (list of at least 1 and at most 20 integer from 1 to 99) gives integer from 0 to 9.\n> Starts a run.\n",
        Some(&profile("name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"calc\"\n")),
    )
    .unwrap();
    let server = &out.files()["runs_mcp/server.py"];
    assert!(
        holds(
            server,
            "    run: Annotated[str, Field(max_length=4, pattern=\"^(?:[A-Z]-[0-9]{2})$\", description=\"Run: at most 4 characters, written as RunId.\")],"
        ),
        "{server}"
    );
    assert!(
        holds(
            server,
            "title: Annotated[str, Field(min_length=3, max_length=40, "
        ),
        "{server}"
    );
    assert!(holds(server, "exactly 64 characters"), "{server}");
    assert!(
        holds(server, "Field(min_length=1, max_length=20, "),
        "{server}"
    );
    let contract = &out.files()["runs_mcp/contract.py"];
    assert!(holds(contract, "re.fullmatch("), "{contract}");
}

#[test]
fn times_are_datetimes_and_dates() {
    let out = generate_with(
        "Model Diary, version 1.\n\nOperation schedule with at (moment) and day (date) gives moment.\n> Schedules a reminder.\n",
        Some(&profile("name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"calc\"\n")),
    )
    .unwrap();
    let server = &out.files()["diary_mcp/server.py"];
    assert!(
        holds(
            server,
            "from collections.abc import Callable, Iterable\nfrom datetime import date, datetime\nfrom typing import"
        ),
        "{server}"
    );
    assert!(
        holds(
            server,
            "    at: Annotated[datetime, Field(description=\"At: a moment in UTC, as 2026-12-24T09:30:00Z.\")],"
        ),
        "{server}"
    );
    assert!(
        holds(
            server,
            "    day: Annotated[date, Field(description=\"Day: a date, as 2026-12-24.\")],"
        ),
        "{server}"
    );
    assert!(holds(server, ") -> datetime:"), "{server}");
    let contract = &out.files()["diary_mcp/contract.py"];
    assert!(holds(contract, "must be a moment in UTC"), "{contract}");
    let tools = &out.files()["diary_mcp/tools.py"];
    assert!(holds(tools, "kind=\"moment\""), "{tools}");
}

#[test]
fn objects_are_models_and_kinds_are_discriminated_unions() {
    let m = "Model Sites, version 1.\n\nA Site has:\n> A place surveyed.\n  - name: text of at most 40 characters\n  - settings: Settings\n  - pin: optional PinPoint\n  - elevation: Elevation\n\nA Settings has:\n  - level: integer from 0 to 9\n\nA PinPoint has:\n  - latitude: integer from negative 90 to 90\n\nAn Elevation is abstract.\n\nA AutoElevation is a kind of Elevation.\n\nA ListedElevation is a kind of Elevation and has:\n  - heights: list of at most 8 integer from 0 to 9000\n\nOperation survey with site (Site) gives integer from 0 to 9.\n> The level a survey of the site gives.\n";
    let p =
        profile("name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"sites\"\n");
    let out = generate_with(m, Some(&p)).unwrap();
    let models = &out.files()["sites_mcp/models.py"];
    for want in [
        "class Settings(BaseModel):",
        "    kind: Literal[\"ListedElevation\"] = \"ListedElevation\"\n",
        "Elevation = Annotated[\n    AutoElevation | ListedElevation,\n    Field(discriminator=\"kind\"),\n]\n",
        "    pin: Annotated[PinPoint | None, Field(",
    ] {
        assert!(holds(models, want), "{want}\n{models}");
    }
    // A class comes after the classes it holds.
    assert!(models.find("class Site(").unwrap() > models.find("Elevation = ").unwrap());
    let server = &out.files()["sites_mcp/server.py"];
    assert!(holds(server, "from .models import Site\n"), "{server}");
    assert!(
        holds(server, "    site: Annotated[Site, Field("),
        "{server}"
    );
    let tools = &out.files()["sites_mcp/tools.py"];
    assert!(
        holds(tools, "SITE = Part(\n    name=\"Site\",\n    tagged=False,"),
        "{tools}"
    );
    assert!(
        holds(tools, "parts=(AUTO_ELEVATION, LISTED_ELEVATION)"),
        "{tools}"
    );
}

/// An object that belongs to one of two owners, given to a tool: one field
/// per owner, the owner's identifier, exactly one set (pydantic and the
/// contract).
#[test]
fn an_object_of_one_of_two_owners_names_exactly_one() {
    let text = "Model Site, version 1.\n\nA Floor has:\n  - level: integer from 0 to 20, initially 0\n\nA Wall has:\n  - height: integer from 0 to 9000, initially 2700\n\nA Load belongs to a Floor or a Wall and has:\n  - weight: integer from 0 to 100000, initially 0\n\nAssociation Supports:\n  - floor: optional Floor\n  - loads: list of Load\n\nAssociation Carries:\n  - wall: optional Wall\n  - loads: list of Load\n\nOperation weigh with load (Load) gives integer from 0 to 100000.\n> The weight of a load.\n";
    let p = profile(
        "name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"site_library\"\n",
    );
    let out = generate_with(text, Some(&p)).unwrap();
    let models = &out.files()["site_mcp/models.py"];
    assert!(holds(
        models,
        "from pydantic import BaseModel, ConfigDict, Field, model_validator"
    ));
    assert!(
        holds(
            models,
            "    floor: str | None = Field(default=None, min_length=1)\n"
        ),
        "{models}"
    );
    assert!(
        holds(
            models,
            "        owners = [self.floor, self.wall]\n        if sum(owner is not None for owner in owners) != 1:\n"
        ),
        "{models}"
    );
    let tools = &out.files()["site_mcp/tools.py"];
    assert!(
        holds(tools, "    owners=(\"floor\", \"wall\"),\n"),
        "{tools}"
    );
}
