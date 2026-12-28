//! The units of a file: its sizes are read and written in them, whatever the unit
//! an edit is asked in.

use crate::building::{Building, Done, Record, refuse};
use crate::number::Decimal;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Units {
    /// Of one unit of length of the file.
    pub metres: f64,
    /// Units of length of the file in a millimetre.
    pub millimetre: Decimal,
    /// Of one unit of area, and of volume; none when the file does not say.
    pub square_metres: Option<f64>,
    pub cubic_metres: Option<f64>,
}

/// The power of ten a prefix stands for.
fn power(prefix: &str) -> Option<i32> {
    Some(match prefix.trim_matches('.') {
        "" => 0,
        "EXA" => 18,
        "PETA" => 15,
        "TERA" => 12,
        "GIGA" => 9,
        "MEGA" => 6,
        "KILO" => 3,
        "HECTO" => 2,
        "DECA" => 1,
        "DECI" => -1,
        "CENTI" => -2,
        "MILLI" => -3,
        "MICRO" => -6,
        "NANO" => -9,
        "PICO" => -12,
        _ => return None,
    })
}

impl Building {
    /// The size of a unit in metres, or in square or cubic metres, and the power of
    /// ten when it is one.
    fn size(&self, unit: &Record, dimension: i32) -> Option<(f64, Option<i32>)> {
        match unit.class.as_str() {
            "SiUnit" => {
                let n = power(unit.said("prefix"))? * dimension;
                let of = unit.said("name").trim_matches('.');
                let right = ["METRE", "SQUARE_METRE", "CUBIC_METRE"][dimension as usize - 1];
                (of == right).then(|| (10f64.powi(n), Some(n)))
            }
            "ConvertedUnit" => {
                let m = self.find(unit.text("factor")?)?;
                let value = m.fields.get("value")?.get("number")?.as_str()?;
                let of = self.find(m.text("unit")?)?;
                if of.class == "ConvertedUnit" {
                    return None;
                }
                let (size, _) = self.size(&of, dimension)?;
                Some((Decimal::read(value)?.value() * size, None))
            }
            _ => None,
        }
    }

    pub fn units(&self) -> Done<Units> {
        let of = |quantity: &str, dimension: i32| -> Option<(f64, Option<i32>)> {
            let project = self.at(self.of_class("Project").next()?);
            let all = self.find(project.text("units")?)?.list("units");
            let unit = (all.iter().filter_map(|n| self.find(n)))
                .find(|u| u.said("quantity").trim_matches('.') == quantity)?;
            self.size(&unit, dimension)
        };
        let Some((metres, power)) = of("LENGTHUNIT", 1) else {
            return refuse("the file does not say its unit of length in a way that is read here");
        };
        let millimetre = match power {
            Some(n) => Decimal::whole(1).shifted(-3 - n),
            None => Decimal::near(0.001 / metres),
        };
        let Some(millimetre) = millimetre.filter(|m| !m.is_zero()) else {
            return refuse("the unit of length of the file is too large or too small");
        };
        Ok(Units {
            metres,
            millimetre,
            square_metres: of("AREAUNIT", 2).map(|x| x.0),
            cubic_metres: of("VOLUMEUNIT", 3).map(|x| x.0),
        })
    }
}

impl Units {
    /// Millimetres, in the unit of the file.
    pub fn of_mm(&self, mm: i64) -> Done<Decimal> {
        match Decimal::whole(mm).times(self.millimetre) {
            Some(d) => Ok(d),
            None => refuse(format!("{mm} mm is no size in this file")),
        }
    }

    /// A size of the file, in millimetres.
    pub fn mm(&self, size: f64) -> f64 {
        size * self.metres * 1000.0
    }

    /// The same, to a thousandth.
    pub fn said(&self, size: f64) -> String {
        let text = format!("{:.3}", self.mm(size));
        let text = text.trim_end_matches('0').trim_end_matches('.');
        if text == "-0" {
            "0".into()
        } else {
            text.into()
        }
    }
}
