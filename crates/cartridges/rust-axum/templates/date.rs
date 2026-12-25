//! A day, in JSON and in the database.

use std::error::Error;

use bytes::BytesMut;
use jiff::civil;
use serde::{Deserialize, Serialize};
use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, to_sql_checked};

/// A day, written `2026-12-24` and in no other way: the library would also
/// read a day with a time, and drop the time without a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Date(civil::Date);

impl TryFrom<String> for Date {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Date, Self::Error> {
        match text.parse::<civil::Date>() {
            Ok(day) if day.to_string() == text => Ok(Date(day)),
            _ => Err("expected a day written as YYYY-MM-DD"),
        }
    }
}

impl From<Date> for String {
    fn from(day: Date) -> String {
        day.0.to_string()
    }
}

impl<'a> FromSql<'a> for Date {
    fn from_sql(ty: &Type, raw: &'a [u8]) -> Result<Date, Box<dyn Error + Sync + Send>> {
        civil::Date::from_sql(ty, raw).map(Date)
    }

    fn accepts(ty: &Type) -> bool {
        <civil::Date as FromSql>::accepts(ty)
    }
}

impl ToSql for Date {
    fn to_sql(
        &self,
        ty: &Type,
        out: &mut BytesMut,
    ) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        self.0.to_sql(ty, out)
    }

    fn accepts(ty: &Type) -> bool {
        <civil::Date as ToSql>::accepts(ty)
    }

    to_sql_checked!();
}
