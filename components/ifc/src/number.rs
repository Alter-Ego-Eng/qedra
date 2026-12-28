//! Numbers as the file writes them, added and halved exactly in decimal: a
//! width made larger and then smaller by as much is written as it was.

use std::cmp::Ordering;

/// `digits` × 10^-`places`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Decimal {
    digits: i128,
    places: u32,
}

/// The most places after the point: a product is rounded to them.
const PLACES: u32 = 12;

impl Decimal {
    pub const ZERO: Decimal = Decimal {
        digits: 0,
        places: 0,
    };

    pub fn whole(n: i64) -> Decimal {
        Decimal {
            digits: n.into(),
            places: 0,
        }
    }

    /// A number of a STEP file: `1200.`, `-1.5E-3`.
    pub fn read(text: &str) -> Option<Decimal> {
        let (number, exponent) = match text.find(['E', 'e']) {
            Some(at) => (&text[..at], text[at + 1..].parse::<i32>().ok()?),
            None => (text, 0),
        };
        let (whole, part) = number.split_once('.').unwrap_or((number, ""));
        let digits: i128 = format!("{whole}{part}").parse().ok()?;
        let places = i32::try_from(part.len()).ok()?.checked_sub(exponent)?;
        if !(-20..=40).contains(&places) {
            return (digits == 0).then_some(Decimal::ZERO);
        }
        Some(match u32::try_from(places) {
            Ok(places) => Decimal { digits, places },
            Err(_) => Decimal {
                digits: digits.checked_mul(10i128.checked_pow(places.unsigned_abs())?)?,
                places: 0,
            },
        })
    }

    /// The decimal nearest to `x`, with the places that a product keeps.
    pub fn near(x: f64) -> Option<Decimal> {
        Decimal::read(&format!("{x:.*}", PLACES as usize)).map(Decimal::shortest)
    }

    fn at(self, places: u32) -> Option<i128> {
        self.digits
            .checked_mul(10i128.checked_pow(places.checked_sub(self.places)?)?)
    }

    pub fn plus(self, other: Decimal) -> Option<Decimal> {
        let places = self.places.max(other.places);
        Some(Decimal {
            digits: self.at(places)?.checked_add(other.at(places)?)?,
            places,
        })
    }

    pub fn minus(self, other: Decimal) -> Option<Decimal> {
        self.plus(other.negative())
    }

    pub fn negative(self) -> Decimal {
        Decimal {
            digits: -self.digits,
            places: self.places,
        }
    }

    pub fn half(self) -> Option<Decimal> {
        self.exact_times(Decimal {
            digits: 5,
            places: 1,
        })
        .map(Decimal::shortest)
    }

    fn exact_times(self, other: Decimal) -> Option<Decimal> {
        Some(Decimal {
            digits: self.digits.checked_mul(other.digits)?,
            places: self.places + other.places,
        })
    }

    /// The product, rounded to twelve places.
    pub fn times(self, other: Decimal) -> Option<Decimal> {
        let exact = self.shortest().exact_times(other.shortest())?;
        if exact.places <= PLACES {
            return Some(exact.shortest());
        }
        let unit = 10i128.checked_pow(exact.places - PLACES)?;
        let half = if exact.digits < 0 {
            -unit / 2
        } else {
            unit / 2
        };
        let digits = exact.digits.checked_add(half)? / unit;
        Some(
            Decimal {
                digits,
                places: PLACES,
            }
            .shortest(),
        )
    }

    /// Times ten to the power `n`.
    pub fn shifted(self, n: i32) -> Option<Decimal> {
        let places = i32::try_from(self.places).ok()? - n;
        Some(match u32::try_from(places) {
            Ok(places) => Decimal { places, ..self },
            Err(_) => Decimal {
                digits: (self.digits).checked_mul(10i128.checked_pow(places.unsigned_abs())?)?,
                places: 0,
            },
        })
    }

    pub fn is_zero(self) -> bool {
        self.digits == 0
    }

    pub fn value(self) -> f64 {
        // Through the text: the nearest number, whatever the digits.
        self.text(false).parse().unwrap_or(f64::NAN)
    }

    /// The same without the zeros at its end.
    fn shortest(mut self) -> Decimal {
        while self.places > 0 && self.digits % 10 == 0 {
            self.digits /= 10;
            self.places -= 1;
        }
        self
    }

    /// As a real number of a STEP file, which has a point always; `wide` keeps
    /// the zeros at its end.
    pub fn text(self, wide: bool) -> String {
        let of = if wide { self } else { self.shortest() };
        let digits = format!(
            "{:0>width$}",
            of.digits.unsigned_abs(),
            width = of.places as usize + 1
        );
        let (whole, part) = digits.split_at(digits.len() - of.places as usize);
        let sign = if of.digits < 0 { "-" } else { "" };
        format!("{sign}{whole}.{part}")
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Decimal) -> Option<Ordering> {
        self.minus(*other).map(|d| d.digits.cmp(&0))
    }
}

/// `text` with `by` added, written the way `text` is: where that ends with a
/// zero, so many places are kept.
pub fn added(text: &str, by: Decimal) -> Option<String> {
    if by.is_zero() {
        return Some(text.to_string());
    }
    let old = Decimal::read(text)?;
    let sum = old.plus(by)?;
    let written = match text.find(['E', 'e']) {
        // The digits that the exponent hides are no choice of the writer's.
        Some(_) => sum.text(false),
        None if text.contains('.') && text.ends_with('0') => {
            let mut kept = sum.shortest();
            if kept.places < old.places {
                let more = old.places - kept.places;
                kept.digits = kept.digits.checked_mul(10i128.checked_pow(more)?)?;
                kept.places = old.places;
            }
            kept.text(true)
        }
        None => sum.text(false),
    };
    Some(match text.contains('.') || !written.ends_with('.') {
        true => written,
        false => written.trim_end_matches('.').to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Decimal {
        Decimal::read(text).unwrap()
    }

    #[test]
    fn there_and_back_is_written_as_it_was() {
        for (text, by, then) in [
            ("1200.", "300", "1500."),
            ("1200.0", "300", "1500.0"),
            ("1.2", "0.35", "1.55"),
            ("4.834999999999996", "0.3", "5.134999999999996"),
            ("1200.000", "0.5", "1200.500"),
            ("0.", "0.5", "0.5"),
            ("-0.15", "0.15", "0."),
            ("1200", "50", "1250"),
        ] {
            let there = added(text, d(by)).unwrap();
            assert_eq!(there, then);
            assert_eq!(
                d(&added(&there, d(by).negative()).unwrap()),
                d(text),
                "{text}"
            );
        }
        assert_eq!(added("1500.0", d("-300")).unwrap(), "1200.0");
        assert_eq!(
            added("5.134999999999996", d("-0.3")).unwrap(),
            "4.834999999999996"
        );
        assert_eq!(added("1.2E3", d("300")).unwrap(), "1500.");
        assert_eq!(added("7.E-1", d("0")).unwrap(), "7.E-1");
    }

    #[test]
    fn products_and_halves() {
        assert_eq!(d("0.3").half().unwrap().text(false), "0.15");
        assert_eq!(d("300").times(d("-0.5")).unwrap().text(false), "-150.");
        assert_eq!(
            d("0.1234567").times(d("0.1234567")).unwrap().text(false),
            "0.015241556775"
        );
        assert_eq!(d("5").shifted(-3).unwrap().text(false), "0.005");
        assert_eq!(d("5").shifted(3).unwrap().text(false), "5000.");
        assert_eq!(Decimal::near(0.1 + 0.2).unwrap().text(false), "0.3");
        assert_eq!(d("1.5E-3").value(), 0.0015);
        assert!(Decimal::read("1.E99").is_none() && d("0.E99").is_zero());
        assert!(d("2.5") > d("2.49"));
    }
}
