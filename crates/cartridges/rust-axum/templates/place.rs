
/// The values a statement is asked with.
pub type Asked<'a> = Vec<&'a (dyn tokio_postgres::types::ToSql + Sync)>;

/// Where a page of an ordered query ended: what its last object is ordered
/// by, and its id, which tells apart objects that are equal in order. So the
/// next page starts there whatever became of that object since. A client
/// gives it back as it is.
#[derive(Clone)]
pub struct Place<K> {
    pub key: K,
    pub id: Uuid,
}

impl<K> Place<K> {
    pub fn of(key: K, id: Uuid) -> Place<K> {
        Place { key, id }
    }
}

impl<K: std::fmt::Display> Serialize for Place<K> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&format_args!("{}{}", self.id, self.key))
    }
}

impl<'de, K: std::str::FromStr> Deserialize<'de> for Place<K> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // An id has 36 characters; the key is the rest.
        let text = String::deserialize(d)?;
        let id = text.get(..36).and_then(|id| id.parse().ok());
        let key = text.get(36..).and_then(|key| key.parse().ok());
        match (key, id) {
            (Some(key), Some(id)) => Ok(Place { key, id }),
            _ => Err(serde::de::Error::custom("not the next of a page")),
        }
    }
}
