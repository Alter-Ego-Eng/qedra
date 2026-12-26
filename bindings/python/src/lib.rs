//! `qedra._core`: qed as a library for Python (step 60b). The classes and
//! functions are generated from `model/self/library.tuml` (`binding`);
//! `runtime` is what they call.

/// Laid out by its printing grammar, not by rustfmt.
#[rustfmt::skip]
#[path = "../../../generated/self/python/binding.rs"]
mod binding;
mod runtime;

/// The compiled part of the package `qedra`.
#[pyo3::pymodule]
#[pyo3(name = "_core")]
mod core {
    use pyo3::pyfunction;

    #[pymodule_export]
    use super::binding::Workspace;

    /// For the tests: a call whose work panics.
    #[pyfunction]
    #[pyo3(name = "_panic")]
    fn panic(py: pyo3::Python<'_>) -> pyo3::PyResult<()> {
        super::runtime::panic(py)
    }

    #[pymodule_init]
    fn init(_module: &pyo3::Bound<'_, pyo3::types::PyModule>) -> pyo3::PyResult<()> {
        super::runtime::quiet_panics();
        Ok(())
    }
}
