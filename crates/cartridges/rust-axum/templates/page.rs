//! A list of objects, a page at a time.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// The most objects of one answer. The statements of `src/store.rs` ask for
/// one more, which says whether there is a next page.
pub const MOST: usize = 100;

/// Where to go on (`?after=…`): the `next` of the page before.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct After {
    #[serde(default)]
    pub after: Option<Uuid>,
}

/// Objects in order, and where the next page starts; `null` on the last.
#[derive(Serialize)]
pub struct Page<T, P = Uuid> {
    pub items: Vec<T>,
    pub next: Option<P>,
}

impl<T, P> Page<T, P> {
    /// The first `most` of `items`: one more says that others follow.
    pub fn of(mut items: Vec<T>, most: usize, place: impl Fn(&T) -> P) -> Page<T, P> {
        let more = items.len() > most;
        items.truncate(most);
        let next = if more { items.last().map(place) } else { None };
        Page { items, next }
    }
}
