//! `qedra_ifc._core`: the two operations, bytes in and bytes and JSON out. What Python
//! sees is `python/qedra_ifc/__init__.py`.

/// The compiled part of the package `qedra_ifc`.
#[pyo3::pymodule]
#[pyo3(name = "_core")]
mod core {
    use pyo3::exceptions::PyValueError;
    use pyo3::prelude::*;
    use pyo3::types::PyDict;
    use qed_ifc::{Building, Refused};

    /// A refusal, or a fault, whose reasons are the arguments of the exception.
    ///
    /// Where the refusal is a question, the exception has `choices`: a list of dictionaries,
    /// each with the `field` of the change that answers it and its `values`.
    fn raise(e: Refused) -> PyErr {
        let err = PyValueError::new_err(e.reasons);
        Python::attach(|py| {
            let all: Vec<Bound<'_, PyDict>> = e
                .choices
                .iter()
                .filter_map(|c| {
                    let one = PyDict::new(py);
                    one.set_item("field", &c.field).ok()?;
                    one.set_item("values", &c.values).ok()?;
                    Some(one)
                })
                .collect();
            let _ = err.value(py).setattr("choices", all);
        });
        err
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
            let change = serde_json::from_str(change).map_err(|e| Refused::of(vec![e.to_string()]))?;
            let done = qed_ifc::edit(data, &change)?;
            Ok((done.building.bytes(), done.report.to_string()))
        })
    }
}
