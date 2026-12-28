//! qed's own metamodels (`model/self/`), built into the binary, for the
//! transformations qed runs itself (`model/transformations/`): parsed once,
//! the IR with its packages composed into one metamodel (32b).

use std::sync::LazyLock;

use crate::ir::Model;
use crate::tuml;

fn parse(name: &str, text: &str, used: &[Model]) -> Model {
    tuml::parse_with(text, used).unwrap_or_else(|e| panic!("model/self/{name}.tuml: {e}"))
}

static QED: LazyLock<Model> = LazyLock::new(|| {
    let types = parse("types", include_str!("../../../model/self/types.tuml"), &[]);
    let expressions = parse(
        "expressions",
        include_str!("../../../model/self/expressions.tuml"),
        std::slice::from_ref(&types),
    );
    let machines = parse(
        "machines",
        include_str!("../../../model/self/machines.tuml"),
        &[expressions.clone(), types.clone()],
    );
    let instances = parse(
        "instances",
        include_str!("../../../model/self/instances.tuml"),
        &[expressions.clone(), machines.clone()],
    );
    let packages = [expressions, types, machines, instances];
    let qed = parse(
        "qed",
        include_str!("../../../model/self/qed.tuml"),
        &packages,
    );
    tuml::workspace::compose(&qed, &packages)
});

static BOUNDED: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "bounded",
        include_str!("../../../model/self/bounded.tuml"),
        &[],
    )
});

static PROCEDURE: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "procedure",
        include_str!("../../../model/self/procedure.tuml"),
        &[],
    )
});

static PROFILE: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "profile",
        include_str!("../../../model/self/profile.tuml"),
        &[],
    )
});

static STRUCTURE: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "structure",
        include_str!("../../../model/self/structure.tuml"),
        &[],
    )
});

static PSM: LazyLock<Model> =
    LazyLock::new(|| parse("psm", include_str!("../../../model/self/psm.tuml"), &[]));

static PATCHES: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "patches",
        include_str!("../../../model/self/patches.tuml"),
        &[],
    )
});

/// Patches, and the answers that hold one (`patches.tuml`).
pub fn patches() -> &'static Model {
    &PATCHES
}

/// The IR (`qed.tuml` with its packages).
pub fn qed() -> &'static Model {
    &QED
}

/// The bounded view of fixed-size targets (`bounded.tuml`).
pub fn bounded() -> &'static Model {
    &BOUNDED
}

/// Procedures (`procedure.tuml`).
pub fn procedure() -> &'static Model {
    &PROCEDURE
}

/// Data structures of a metamodel (`structure.tuml`).
pub fn structure() -> &'static Model {
    &STRUCTURE
}

/// Target profiles (`profile.tuml`).
pub fn profile() -> &'static Model {
    &PROFILE
}

/// The platform-specific model of a service (`psm.tuml`).
pub fn psm() -> &'static Model {
    &PSM
}

static C: LazyLock<Model> =
    LazyLock::new(|| parse("c", include_str!("../../../model/self/c.tuml"), &[]));

/// The part of C qed writes for embedded targets (`c.tuml`, step 54d).
pub fn c() -> &'static Model {
    &C
}

static RUST: LazyLock<Model> =
    LazyLock::new(|| parse("rust", include_str!("../../../model/self/rust.tuml"), &[]));

/// The part of Rust qed writes for `no_std` targets (`rust.tuml`, steps 54d
/// and 56c).
pub fn rust() -> &'static Model {
    &RUST
}

static SYSTEM_VERILOG: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "system-verilog",
        include_str!("../../../model/self/system-verilog.tuml"),
        &[],
    )
});

/// The part of SystemVerilog qed writes for hardware targets
/// (`system-verilog.tuml`, step 54d).
pub fn system_verilog() -> &'static Model {
    &SYSTEM_VERILOG
}

static DATA_TYPES: LazyLock<Model> = LazyLock::new(|| {
    let types = parse("types", include_str!("../../../model/self/types.tuml"), &[]);
    let expressions = parse(
        "expressions",
        include_str!("../../../model/self/expressions.tuml"),
        std::slice::from_ref(&types),
    );
    let packages = [expressions, types];
    let data = parse(
        "data-types",
        include_str!("../../../model/self/data-types.tuml"),
        &packages,
    );
    tuml::workspace::compose(&data, &packages)
});

/// The types of a model's data (`data-types.tuml`, step 60g).
pub fn data_types() -> &'static Model {
    &DATA_TYPES
}

static PYTHON: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "python",
        include_str!("../../../model/self/python.tuml"),
        &[],
    )
});

/// The part of Python qed writes from a grammar (`python.tuml`, step 60g).
pub fn python() -> &'static Model {
    &PYTHON
}

/// A metamodel composed with the package `contracts.tuml`.
fn with_contracts(name: &str, text: &str) -> Model {
    let contracts = parse(
        "contracts",
        include_str!("../../../model/self/contracts.tuml"),
        &[],
    );
    let packages = [contracts];
    tuml::workspace::compose(&parse(name, text, &packages), &packages)
}

static TOOL_SERVER: LazyLock<Model> = LazyLock::new(|| {
    with_contracts(
        "tool-server",
        include_str!("../../../model/self/tool-server.tuml"),
    )
});

static DOCUMENT_STORE: LazyLock<Model> = LazyLock::new(|| {
    with_contracts(
        "document-store",
        include_str!("../../../model/self/document-store.tuml"),
    )
});

/// A store of a model's objects as documents (`document-store.tuml`, step
/// 56c).
pub fn document_store() -> &'static Model {
    &DOCUMENT_STORE
}

/// A server that serves the operations of a library as tools
/// (`tool-server.tuml`, step 56c).
pub fn tool_server() -> &'static Model {
    &TOOL_SERVER
}

static FIRESTORE: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "firestore",
        include_str!("../../../model/self/firestore.tuml"),
        &[],
    )
});

/// The files Firestore reads beside a store (`firestore.tuml`, step 56c).
pub fn firestore() -> &'static Model {
    &FIRESTORE
}

static TYPESCRIPT: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "typescript",
        include_str!("../../../model/self/typescript.tuml"),
        &[],
    )
});

/// The part of TypeScript qed writes from a grammar (`typescript.tuml`,
/// step 60g).
pub fn typescript() -> &'static Model {
    &TYPESCRIPT
}

static APPLICATION: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "application",
        include_str!("../../../model/self/application.tuml"),
        &[],
    )
});

/// A web application over a versioned document (`application.tuml`, step
/// 51a).
pub fn application() -> &'static Model {
    &APPLICATION
}

static TARGET: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "target",
        include_str!("../../../model/self/target.tuml"),
        &[],
    )
});

/// The conventions of a target language (`target.tuml`).
pub fn target() -> &'static Model {
    &TARGET
}

static SQL: LazyLock<Model> =
    LazyLock::new(|| parse("sql", include_str!("../../../model/self/sql.tuml"), &[]));

static INTERFACE: LazyLock<Model> = LazyLock::new(|| {
    parse(
        "interface",
        include_str!("../../../model/self/interface.tuml"),
        &[],
    )
});

/// The interface of a library, whatever its language (`interface.tuml`,
/// step 60).
pub fn interface() -> &'static Model {
    &INTERFACE
}

static SENTENCES: LazyLock<Model> = LazyLock::new(|| {
    let types = parse("types", include_str!("../../../model/self/types.tuml"), &[]);
    let expressions = parse(
        "expressions",
        include_str!("../../../model/self/expressions.tuml"),
        std::slice::from_ref(&types),
    );
    let machines = parse(
        "machines",
        include_str!("../../../model/self/machines.tuml"),
        &[expressions.clone(), types.clone()],
    );
    let instances = parse(
        "instances",
        include_str!("../../../model/self/instances.tuml"),
        &[expressions.clone(), machines.clone()],
    );
    let packages = [expressions, types, machines, instances];
    let sentences = parse(
        "sentences",
        include_str!("../../../model/self/sentences.tuml"),
        &packages,
    );
    tuml::workspace::compose(&sentences, &packages)
});

/// qed's own language as sentences (`sentences.tuml`, step 56a).
pub fn sentences() -> &'static Model {
    &SENTENCES
}

/// The part of SQL qed writes (`sql.tuml`, step 54d).
pub fn sql() -> &'static Model {
    &SQL
}

/// Plans and their summaries, with the packages they use.
static PLANS: LazyLock<(Model, Model)> = LazyLock::new(|| {
    let library = parse(
        "library",
        include_str!("../../../model/self/library.tuml"),
        &[],
    );
    let ownership = parse(
        "ownership",
        include_str!("../../../model/self/ownership.tuml"),
        &[],
    );
    let mut used = vec![library, ownership];
    let plan = parse("plan", include_str!("../../../model/self/plan.tuml"), &used);
    let whole = tuml::workspace::compose(&plan, &used);
    used.push(plan);
    let summary = parse(
        "summary",
        include_str!("../../../model/self/summary.tuml"),
        &used,
    );
    (whole, tuml::workspace::compose(&summary, &used))
});

/// What a change will do (`plan.tuml` with its packages, step 64a).
pub fn plan() -> &'static Model {
    &PLANS.0
}

/// The summary of a plan (`summary.tuml` with its packages).
pub fn summary() -> &'static Model {
    &PLANS.1
}

/// A metamodel, read when it is first asked for.
type Metamodel = fn() -> &'static Model;

/// The metamodels an outside transformation may name (step 50), by the names
/// of their models.
const NAMED: &[(&str, Metamodel)] = &[
    ("Qed", qed),
    ("Bounded", bounded),
    ("Procedure", procedure),
    ("Profile", profile),
    ("Target", target),
    ("Psm", psm),
    ("Structure", structure),
    ("DataTypes", data_types),
    ("ToolServer", tool_server),
    ("DocumentStore", document_store),
    ("Interface", interface),
    ("C", c),
    ("Rust", rust),
    ("SystemVerilog", system_verilog),
    ("Python", python),
    ("TypeScript", typescript),
    ("Sql", sql),
    ("Firestore", firestore),
    ("Plan", plan),
    ("Summary", summary),
];

/// The metamodel of qed's own of that name.
pub fn named(name: &str) -> Option<&'static Model> {
    NAMED.iter().find(|(n, _)| *n == name).map(|(_, m)| m())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_metamodel_is_found_by_the_name_of_its_model() {
        for (name, m) in super::NAMED {
            assert_eq!(m().name, *name);
        }
    }
}
