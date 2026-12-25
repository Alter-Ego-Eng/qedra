//! A list of objects, a page at a time.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The most objects of one answer. The statements of `src/store.rs` ask for
/// one more, which says whether there is a next page.
const MOST: usize = 100;

/// Where to go on (`?after=…`): the `next` of the page before.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct After {
    #[serde(default)]
    pub after: Option<Uuid>,
}

/// Objects by id, and where the next page starts; `null` on the last.
#[derive(Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<Uuid>,
}

impl<T> Page<T> {
    pub fn of(mut items: Vec<T>, id: impl Fn(&T) -> Uuid) -> Page<T> {
        let more = items.len() > MOST;
        items.truncate(MOST);
        let next = if more { items.last().map(id) } else { None };
        Page { items, next }
    }
}
