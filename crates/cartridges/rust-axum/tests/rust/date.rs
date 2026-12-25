// Added to the generated `src/date.rs` of a service that holds dates by
// `scripts/check-generated-services.sh`: what it reads as a day, and as a
// moment, which is the library's own type.

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, from_value, json, to_value};

    #[test]
    fn a_day_is_read_as_it_is_written_and_no_other_way() {
        let day: Date = from_value(json!("2026-12-24")).expect("a day");
        assert_eq!(to_value(day).expect("a text"), json!("2026-12-24"));
        for other in [
            json!("2026-12-24T23:30:00-05:00"),
            json!("2026-12-24T23:30:00"),
            json!("20261224"),
            json!("2026-02-30"),
            json!(" 2026-12-24"),
            json!(""),
            json!(20_261_224),
            Value::Null,
        ] {
            assert!(from_value::<Date>(other.clone()).is_err(), "read {other}");
        }
    }

    #[test]
    fn a_moment_says_its_offset() {
        let moment: jiff::Timestamp = from_value(json!("2026-12-24T10:00:00+02:00")).expect("read");
        assert_eq!(to_value(moment).expect("a text"), json!("2026-12-24T08:00:00Z"));
        for other in ["2026-12-24T10:00:00", "2026-12-24", "2026-12-24T25:00:00Z"] {
            assert!(from_value::<jiff::Timestamp>(json!(other)).is_err(), "read {other}");
        }
    }
}
