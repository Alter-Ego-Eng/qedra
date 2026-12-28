//! `qedra_ifc._core`: the two operations, bytes in and bytes and JSON out. What Python
//! sees is `python/qedra_ifc/__init__.py`.

/// The compiled part of the package `qedra_ifc`.
#[pyo3::pymodule]
#[pyo3(name = "_core")]
mod core {
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use qed_ifc::{Building, Refused};

    /// A refusal, or a fault, whose reasons are the arguments of the exception.
    fn raise(e: Refused) -> PyErr {
        PyValueError::new_err(e.0)
    }

    fn quietly<T: Send>(
        py: Python<'_>,
        work: impl FnOnce() -> Result<T, Refused> + Send,
    ) -> PyResult<T> {
        // Other threads go on: a file of tens of megabytes takes seconds.
        py.detach(work).map_err(raise)
    }

    #[pyfunction]
    fn look(py: Python<'_>, data: &[u8]) -> PyResult<String> {
        quietly(
            py,
            || Ok(qed_ifc::look(&Building::read(data)?)?.to_string()),
        )
    }

    #[pyfunction]
    fn edit(py: Python<'_>, data: &[u8], change: &str) -> PyResult<(Vec<u8>, String)> {
        quietly(py, || {
            let change = serde_json::from_str(change).map_err(|e| Refused(vec![e.to_string()]))?;
            let done = qed_ifc::edit(data, &change)?;
            Ok((done.building.bytes(), done.report.to_string()))
        })
    }
}
