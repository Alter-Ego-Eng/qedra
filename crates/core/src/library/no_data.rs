//! The library built without the package that reads data files (the feature
//! `records`): its operations on them say so.

use qed_model::library::{DataEdited, DataRead, Failure};

use super::{Library, misuse};

pub(super) type Read = ();

fn absent<T>() -> Result<T, Failure> {
    Err(misuse(
        "this library was built without the feature `records`: it reads no data files",
    ))
}

impl Library {
    pub(super) fn data_read(
        &self,
        _: [&str; 3],
        _: Option<Vec<String>>,
    ) -> Result<DataRead, Failure> {
        absent()
    }

    pub(super) fn data_edited(&self, _: [&str; 3], _: &str) -> Result<DataEdited, Failure> {
        absent()
    }
}
