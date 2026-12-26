//! What the generated binding calls: calls without the interpreter's
//! lock, failures as exceptions, and Ctrl-C.
//! Panics, time limits and threads are `qed_core::Library`'s.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use pyo3::prelude::*;
use qed_core::Workspace;
use qed_core::library::{Failure, FailureKind, Library, Operations as _, Settings};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::binding::exception;

/// A value of an enumeration, by its name in the model.
pub fn choice<T: DeserializeOwned>(name: &str) -> Result<T, Failure> {
    serde_json::from_value(name.into()).map_err(|e| Failure {
        kind: FailureKind::Misuse,
        message: format!("{name:?} is no value it may have: {e}"),
    })
}

/// Data of the caller's (`qedra._facts`), as JSON.
pub struct Data(pub String);

impl<'py> FromPyObject<'_, 'py> for Data {
    type Error = PyErr;

    fn extract(given: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        let facts = given.py().import("qedra._facts")?;
        facts.call_method1("encode", (given,))?.extract().map(Data)
    }
}

fn raise(py: Python<'_>, failure: &Failure) -> PyErr {
    let made = py
        .import("qedra._errors")
        .and_then(|m| m.getattr(exception(&failure.kind)))
        .and_then(|class| class.call1((&failure.message,)));
    match made {
        Ok(e) => PyErr::from_value(e),
        Err(e) => e,
    }
}

/// A workspace. The gate, when none is named, is the one inside the package,
/// else the one the `qed` command would find.
pub fn open(
    py: Python<'_>,
    texts: BTreeMap<String, String>,
    mut settings: Settings,
) -> PyResult<Library> {
    if settings.gate.is_none() && !settings.gateless {
        let file: String = py.import("qedra")?.getattr("__file__")?.extract()?;
        let program = format!("qed-check{}", std::env::consts::EXE_SUFFIX);
        let gate = std::path::Path::new(&file)
            .with_file_name("bin")
            .join(program);
        if gate.exists() {
            settings.gate = Some(gate.to_string_lossy().into_owned());
        }
    }
    Library::open(Workspace::new(texts), settings).map_err(|f| raise(py, &f))
}

/// Call the library without the interpreter's lock, so other threads go on;
/// a signal such as Ctrl-C stops the call. The result becomes an object of
/// `class`, of the types generated from the same model (`library_types`).
pub fn call<T: Serialize + Send>(
    py: Python<'_>,
    library: &Library,
    class: &str,
    work: impl FnOnce(&Library) -> Result<T, Failure> + Send,
) -> PyResult<Py<PyAny>> {
    let interrupted: Arc<Mutex<Option<PyErr>>> = Arc::default();
    let told = Arc::clone(&interrupted);
    let library = library.watched(Arc::new(move || {
        let signal = Python::attach(|py| py.check_signals()).err();
        let stop = signal.is_some();
        if stop && let Ok(mut told) = told.lock() {
            *told = signal;
        }
        stop
    }));
    let done = py.detach(|| {
        work(&library).and_then(|result| {
            serde_json::to_string(&result).map_err(|e| Failure {
                kind: FailureKind::Fault,
                message: e.to_string(),
            })
        })
    });
    if let Some(e) = interrupted.lock().ok().and_then(|mut e| e.take()) {
        return Err(e);
    }
    match done {
        Ok(json) => {
            let types = py.import("qedra.library_types")?;
            let made = types.call_method1("decode", (types.getattr(class)?, json))?;
            Ok(made.unbind())
        }
        Err(failure) => Err(raise(py, &failure)),
    }
}

/// A panic is told as a `FaultError`, not on the program's standard error.
/// The hook is this module's own: Rust code of other modules keeps theirs.
pub fn quiet_panics() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        if !thread.name().is_some_and(|n| n.starts_with("qed")) {
            before(info);
        }
    }));
}

/// A gate that panics, for the tests: what a fault of qed looks like.
struct Panics;

impl qed_core::Gate for Panics {
    fn name(&self) -> String {
        "panics".into()
    }
    fn ask(
        &self,
        _: qed_core::Question,
        _: &str,
        _: Option<&qed_core::Limit>,
    ) -> qed_core::Result<String> {
        panic!("as asked")
    }
}

pub fn panic(py: Python<'_>) -> PyResult<()> {
    let ws = Workspace::new([("m.tuml", "Model M, version 1.\n")]);
    let settings = qed_core::library::settings();
    Library::with_gate(ws, Some(Arc::new(Panics)), settings)
        .and_then(|l| l.check("m.tuml", &[]))
        .map(|_| ())
        .map_err(|f| raise(py, &f))
}
