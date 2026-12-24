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
        server.contains(
            "    width: Annotated[float, Field(ge=0.1, le=100, description=\"Width: from 0.1 to 100, with at most 2 decimals, in metres.\", json_schema_extra={\"x-unit\": \"metres\"})],"
        ),
        "{server}"
    );
    // A list: the size of the list, and each value's range.
    assert!(
        server.contains(
            "    loads: Annotated[list[Annotated[int, Field(ge=0, le=50000)]], Field(max_length=8, description=\"Loads: a list of at most 8 values, each from 0 to 50000, in newtons.\""
        ),
        "{server}"
    );
    // An enumeration, with its description; a text, with its length.
    assert!(
        server.contains("    rounding: Annotated[Literal[\"Down\", \"Nearest\", \"Up\"], Field(description=\"Rounding: how a label rounds its value; one of Down, Nearest, Up.\")],"),
        "{server}"
    );
    assert!(
        server.contains("    prefix: Annotated[str, Field(max_length=12, "),
        "{server}"
    );
    // The option of the profile, and the wrapper around every tool.
    assert!(server.contains("    detail: Annotated[Literal[\"brief\", \"full\"], Field(description=\"How much the answer says: brief or full.\")] = \"brief\","), "{server}");
    assert!(
        server.contains(
            "import calculator_library as library\nimport calculator_wrapper as wrapper\n"
        ),
        "{server}"
    );
    assert!(
        server.contains("    return wrapper.around(tool, arguments, options, call)\n"),
        "{server}"
    );
    assert!(server.contains("    return _run(\"filling_time\", {\"volume\": volume, \"flow\": flow}, {\"detail\": detail})\n"), "{server}");
    let tools = &out.files()["calculator_mcp/tools.py"];
    // The profile's names of the library, and the effect of a tool.
    assert!(
        tools.contains("        function=\"time_to_fill\",\n"),
        "{tools}"
    );
    assert!(
        tools.contains("                keyword=\"flow_rate\",\n"),
        "{tools}"
    );
    assert!(tools.contains("        effect=\"writer\",\n"), "{tools}");
    assert!(tools.contains("        refuses=True,\n"), "{tools}");
    assert!(
        tools.contains("        title=\"Rectangle area\",\n"),
        "{tools}"
    );
}

#[test]
fn without_a_wrapper_the_library_is_called_directly() {
    let p = profile("name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"calc\"\n");
    let out = generate_with(&calculator(), Some(&p)).unwrap();
    let server = &out.files()["calculator_mcp/server.py"];
    assert!(!server.contains("as wrapper"), "{server}");
    assert!(server.contains("    return call(arguments)\n"), "{server}");
    assert!(server.contains("SERVER = \"Calculator\"\n"), "{server}");
}

fn refusal(text: &str, settings: &str) -> String {
    let p = profile(&format!(
        "name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"calc\"\n{settings}"
    ));
    match generate_with(text, Some(&p)) {
        Err(CartridgeError::Unsupported { reason, .. }) => reason,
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

#[test]
fn reserved_words_of_python_are_escaped() {
    let out = generate_with(
        "Model M, version 1.\n\nOperation pass with lambda (integer from 0 to 9) gives integer from 0 to 9.\n> Passes the value.\n",
        Some(&profile("name = \"mcp\"\ncartridges = [\"python-mcp\"]\n\n[mcp]\nlibrary = \"calc\"\n")),
    )
    .unwrap();
    let server = &out.files()["m_mcp/server.py"];
    assert!(
        server.contains("def _tool_pass_(\n    lambda_: Annotated[int"),
        "{server}"
    );
}
