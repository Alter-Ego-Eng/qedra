//! Data files of a format of the caller's own (step 50): read once for each
//! workspace, whose texts never change, then asked and edited.

use std::sync::{Arc, PoisonError};

use qed_records::Document;
use serde_json::Value;

use super::{Library, or_fault, problems};
use crate::gate::{Tools, canonical_text};
use crate::{Error, Workspace, data};
use qed_model::library::{DataEdited, DataRead, Failure};

/// The referrers of a record that are listed; their count is always told.
const REFERRERS: usize = 1000;

/// The files read, by their name and those of the grammar and the metamodel.
pub(super) type Read = std::collections::BTreeMap<[String; 3], Arc<Document>>;

/// The file, its grammar and its metamodel.
type Named<'a> = [&'a str; 3];

impl Library {
    /// `work` on the file, read by this call or by one before it.
    fn on_data<T: Send + 'static>(
        &self,
        names: Named<'_>,
        given: &[(&'static str, &str)],
        work: impl FnOnce(&Document, &Tools<'_>) -> crate::Result<T> + Send + 'static,
    ) -> Result<crate::Result<T>, Failure> {
        let names = names.map(String::from);
        let kept = Arc::clone(&self.data);
        self.sized(given, move |ws: &Workspace, tools| {
            let [file, grammar, metamodel] = &names;
            let known = kept
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&names)
                .cloned();
            let document = match known {
                Some(d) => d,
                None => {
                    let reader = data::load(ws, grammar, metamodel, tools)?;
                    let d = Arc::new(data::document(&reader, file, ws.text(file)?)?);
                    kept.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(names.clone(), Arc::clone(&d));
                    d
                }
            };
            work(&document, tools)
        })
    }

    pub(super) fn data_read(
        &self,
        names: Named<'_>,
        ids: Option<Vec<String>>,
    ) -> Result<DataRead, Failure> {
        let file = names[0].to_string();
        let done = self.on_data(names, &[], move |d, tools| {
            let json = match &ids {
                None => {
                    let mut out = Vec::new();
                    d.write_json(&mut out)
                        .map_err(|e| Error::Fault(e.to_string()))?;
                    String::from_utf8(out).map_err(|e| Error::Fault(e.to_string()))?
                }
                Some(ids) => canonical_text(&data::records(d, ids, REFERRERS)?)?,
            };
            Ok(DataRead {
                gate: tools.gate.map(|g| g.name()),
                problems: problems(data::warnings(&file, d))?,
                records: d.len() as i64,
                json: Some(json),
            })
        })?;
        match done {
            Err(Error::Refused { problems: p, .. }) => Ok(DataRead {
                gate: None,
                problems: or_fault(problems(p))?,
                records: 0,
                json: None,
            }),
            done => or_fault(done),
        }
    }

    pub(super) fn data_edited(&self, names: Named<'_>, edits: &str) -> Result<DataEdited, Failure> {
        let (file, text) = (names[0].to_string(), edits.to_string());
        let done = self.on_data(names, &[("edits", edits)], move |d, tools| {
            let e = data::edit(d, &file, &data::edits("edits", &text)?)?;
            Ok(DataEdited {
                gate: tools.gate.map(|g| g.name()),
                problems: Vec::new(),
                text: Some(e.document.text().to_string()),
                json: Some(canonical_text::<Value>(&data::report(&e))?),
            })
        })?;
        match done {
            Err(Error::Refused { problems: p, .. }) => Ok(DataEdited {
                gate: None,
                problems: or_fault(problems(p))?,
                text: None,
                json: None,
            }),
            done => or_fault(done),
        }
    }
}
