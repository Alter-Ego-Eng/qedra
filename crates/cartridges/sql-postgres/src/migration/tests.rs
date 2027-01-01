use qed_model::sql::Check;

use super::*;

fn range(low: Option<&str>, high: Option<&str>, excluded: bool) -> Check {
    Check::RangeCheck {
        column: "x".into(),
        minimum: low.map(str::to_string),
        maximum: high.map(str::to_string),
        minimum_excluded: excluded,
        maximum_excluded: false,
    }
}

fn column(type_name: &str, length: Option<i64>, array: bool) -> ColumnDefinition {
    ColumnDefinition {
        name: "x".into(),
        type_name: type_name.into(),
        length,
        array,
        required: true,
        default: None,
        checks: Vec::new(),
    }
}

#[test]
fn a_check_without_a_name_is_named_as_postgresql_names_it() {
    assert_eq!(fitted("order", "total", "check"), "order_total_check");
    let long = fitted(&"t".repeat(50), &"c".repeat(30), "check1");
    assert_eq!(long.len(), LONGEST);
    assert!(long.starts_with(&"t".repeat(28)) && long.ends_with("c_check1"));
}

#[test]
fn a_rename_never_takes_a_name_in_use() {
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(in_order(&[pair("a", "b")]), [pair("a", "b")]);
    assert_eq!(
        in_order(&[pair("a", "b"), pair("b", "a")]),
        [
            pair("a", "qed_renamed_0"),
            pair("b", "qed_renamed_1"),
            pair("qed_renamed_0", "b"),
            pair("qed_renamed_1", "a"),
        ]
    );
}

#[test]
fn a_question_is_asked_only_where_a_row_may_break_the_check() {
    let old = [range(Some("0"), Some("10"), false)];
    for (new, fine) in [
        (range(Some("0"), Some("20"), false), true),
        (range(Some("-1"), None, false), true),
        (range(None, Some("10"), false), true),
        (range(Some("0"), Some("9"), false), false),
        (range(Some("1"), Some("10"), false), false),
        // The same bound, and its own value left out.
        (range(Some("0"), Some("10"), true), false),
    ] {
        assert_eq!(holds_already(&old, &new), fine, "{new:?}");
    }
    // No bound before, and one now.
    assert!(!holds_already(&[range(Some("0"), None, false)], &old[0]));
}

#[test]
fn a_value_is_converted_exactly_or_not_at_all() {
    let to = |a: &ColumnDefinition, b: &ColumnDefinition| converted(a, b);
    let whole = column("bigint", None, false);
    let number = column("numeric", None, false);
    let text = column("varchar", Some(9), false);
    assert_eq!(to(&whole, &number), Ok(None));
    // A fraction is refused, not rounded.
    assert_eq!(
        to(&number, &whole),
        Ok(Some("trim_scale(\"x\")::text::bigint".into()))
    );
    assert_eq!(to(&whole, &text), Ok(Some("\"x\"::text".into())));
    assert!(!fits(&whole, &text) && !fits(&text, &column("varchar", Some(8), false)));
    // Without a conversion PostgreSQL refuses a text that is too long.
    assert_eq!(to(&text, &column("varchar", Some(3), false)), Ok(None));
    // A time of day would be lost; one value of several cannot be chosen.
    assert_eq!(
        to(
            &column("timestamptz", None, false),
            &column("date", None, false)
        ),
        Err(())
    );
    assert_eq!(to(&column("bigint", None, true), &whole), Err(()));
    assert!(to(&whole, &column("bigint", None, true)).is_ok());
}
