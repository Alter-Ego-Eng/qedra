//! Texts the engine writes from values: a name by a naming convention, a
//! count as a decimal number.

use qed_model::naming;
use qed_model::transformation::Naming;

use crate::{V, shape};

/// `the snake case of …`, `the article of …`: a text by a naming
/// convention; nothing stays nothing.
pub(crate) fn named<'a>(convention: &Naming, value: V<'a>) -> Result<V<'a>, String> {
    Ok(match value {
        V::Text(t) => V::Text(match convention {
            Naming::SnakeCase => naming::snake(&t),
            Naming::KebabCase => naming::kebab(&t),
            Naming::CamelCase => naming::camel(&t),
            Naming::ConstantCase => naming::constant(&t),
            Naming::Words => naming::words(&t),
            Naming::Plural => naming::plural(&t),
            Naming::Article => naming::article(&t, false).to_string(),
            Naming::CapitalArticle => naming::article(&t, true).to_string(),
            Naming::FirstLine => naming::first_line(&t).to_string(),
            Naming::SingleLine => naming::single_line(&t),
            Naming::SentenceCase => naming::sentence_case(&t),
            Naming::Phrase => naming::phrase(&t),
            Naming::PascalCase => naming::pascal(&t),
        }),
        V::Null => V::Null,
        other => {
            return Err(format!(
                "a naming convention needs a text, found {}",
                shape(&other)
            ));
        }
    })
}

/// `the decimal of … with decimals …`: a count of `10^-decimals` as a
/// decimal number (`60` with 2 is `0.6`); nothing stays nothing.
pub(crate) fn decimal<'a>(count: V<'a>, decimals: V<'a>) -> Result<V<'a>, String> {
    Ok(match (count, decimals) {
        (V::Null, _) => V::Null,
        (V::Int(n), V::Int(d)) if (0..=18).contains(&d) => {
            V::Text(qed_model::decimals::text(n, d as u32))
        }
        (n, d) => {
            return Err(format!(
                "\"the decimal of\" needs a number with decimals from 0 to 18, found {} with {}",
                shape(&n),
                shape(&d)
            ));
        }
    })
}
