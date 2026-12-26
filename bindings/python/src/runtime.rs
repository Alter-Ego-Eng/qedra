//! What the generated binding calls: Python objects made from results, calls
//! without the interpreter's lock, failures as exceptions, and Ctrl-C.
//! Panics, time limits and threads are `qed_core::Library`'s.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use pyo3::prelude::*;
use pyo3::types::{PyBool, PyModule, PyTuple};
use qed_core::Workspace;
use qed_core::library::{Failure, FailureKind, Library, Operations as _, Settings};

use crate::binding::exception;

pub type Made<'py> = PyResult<Bound<'py, PyAny>>;

/// Makes objects of the classes of `qedra._results`.
pub struct Maker<'py>(Bound<'py, PyModule>);

impl<'py> Maker<'py> {
    pub fn make(&self, class: &str, fields: Vec<Bound<'py, PyAny>>) -> Made<'py> {
        let fields = PyTuple::new(self.0.py(), fields)?;
        self.0.getattr(class)?.call1(fields)
    }
}

fn maker(py: Python<'_>) -> PyResult<Maker<'_>> {
    py.import("qedra._results").map(Maker)
}

/// A value of a result as Python has it.
pub trait ToPython {
    fn to_python<'py>(&self, to: &Maker<'py>) -> Made<'py>;
}

impl ToPython for String {
    fn to_python<'py>(&self, to: &Maker<'py>) -> Made<'py> {
        Ok(self.into_pyobject(to.0.py())?.into_any())
    }
}

impl ToPython for i64 {
    fn to_python<'py>(&self, to: &Maker<'py>) -> Made<'py> {
        Ok(self.into_pyobject(to.0.py())?.into_any())
    }
}

impl ToPython for bool {
    fn to_python<'py>(&self, to: &Maker<'py>) -> Made<'py> {
        Ok(PyBool::new(to.0.py(), *self).to_owned().into_any())
    }
}

impl<T: ToPython> ToPython for Option<T> {
    fn to_python<'py>(&self, to: &Maker<'py>) -> Made<'py> {
        match self {
            Some(v) => v.to_python(to),
            None => Ok(to.0.py().None().into_bound(to.0.py())),
        }
    }
}

impl<T: ToPython> ToPython for Vec<T> {
    fn to_python<'py>(&self, to: &Maker<'py>) -> Made<'py> {
        let items = self
            .iter()
            .map(|v| v.to_python(to))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(PyTuple::new(to.0.py(), items)?.into_any())
    }
}

/// An enumeration, which Python has as its words.
pub trait Choice: Clone + PartialEq + 'static {
    const VALUES: &'static [(&'static str, Self)];

    fn read(word: &str) -> Result<Self, Failure> {
        let found = Self::VALUES.iter().find(|(w, _)| *w == word);
        found.map(|(_, v)| v.clone()).ok_or_else(|| {
            let words: Vec<&str> = Self::VALUES.iter().map(|(w, _)| *w).collect();
            Failure {
                kind: FailureKind::Misuse,
                message: format!("{word:?} is not one of: {}", words.join(", ")),
            }
        })
    }
}

impl<T: Choice> ToPython for T {
    fn to_python<'py>(&self, to: &Maker<'py>) -> Made<'py> {
        let word = T::VALUES.iter().find(|(_, v)| v == self).map(|(w, _)| *w);
        word.unwrap_or_default().to_string().to_python(to)
    }
}

fn raise(py: Python<'_>, failure: &Failure) -> PyErr {
    let made = maker(py).and_then(|to| {
        let message = failure.message.to_python(&to)?;
        to.make(exception(&failure.kind), vec![message])
    });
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
/// a signal such as Ctrl-C stops the call.
pub fn call<T: ToPython + Send>(
    py: Python<'_>,
    library: &Library,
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
    let done = py.detach(|| work(&library));
    if let Some(e) = interrupted.lock().ok().and_then(|mut e| e.take()) {
        return Err(e);
    }
    match done {
        Ok(result) => Ok(result.to_python(&maker(py)?)?.unbind()),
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
