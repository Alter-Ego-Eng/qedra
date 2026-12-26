//! Exact numbers: fractions of 128-bit integers, and what is known of a
//! number between two of them. Nothing is rounded; what does not fit is
//! `None`, never a wrong number.

use std::cmp::Ordering;

/// A fraction in its lowest terms, its denominator positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rat {
    n: i128,
    d: i128,
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    // At most the size of a positive number: `d` is one of the two.
    i128::try_from(a).unwrap_or(1)
}

impl Rat {
    pub const ZERO: Rat = Rat { n: 0, d: 1 };

    pub fn int(n: impl Into<i128>) -> Rat {
        Rat { n: n.into(), d: 1 }
    }

    pub fn new(n: i128, d: i128) -> Option<Rat> {
        let (n, d) = match d {
            0 => return None,
            1 => return Some(Rat { n, d }),
            d if d < 0 => (n.checked_neg()?, d.checked_neg()?),
            d => (n, d),
        };
        let g = gcd(n, d);
        Some(Rat { n: n / g, d: d / g })
    }

    /// `n` counts of `10^-decimals`.
    pub fn counts(n: i64, decimals: i64) -> Option<Rat> {
        Rat::new(n.into(), 10i128.checked_pow(u32::try_from(decimals).ok()?)?)
    }

    /// A number as JSON or the language writes it: `12`, `-0.05`, `2.5e3`.
    pub fn parse(text: &str) -> Option<Rat> {
        let (body, exponent) = match text.split_once(['e', 'E']) {
            Some((b, e)) => (b, e.parse::<i32>().ok()?),
            None => (text, 0),
        };
        let (negative, body) = match body.strip_prefix('-') {
            Some(b) => (true, b),
            None => (false, body),
        };
        let (whole, part) = body.split_once('.').unwrap_or((body, "0"));
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if !digits(whole) || !digits(part) {
            return None;
        }
        let part = part.trim_end_matches('0');
        let n: i128 = format!("{whole}{part}").parse().ok()?;
        let scale = i32::try_from(part.len()).ok()?.checked_sub(exponent)?;
        let power = 10i128.checked_pow(scale.unsigned_abs())?;
        let n = if negative { -n } else { n };
        if scale >= 0 {
            Rat::new(n, power)
        } else {
            Some(Rat::int(n.checked_mul(power)?))
        }
    }

    pub fn whole(self) -> Option<i64> {
        (self.d == 1).then(|| i64::try_from(self.n).ok()).flatten()
    }

    pub fn sign(self) -> i128 {
        self.n.signum()
    }

    pub fn neg(self) -> Option<Rat> {
        Some(Rat {
            n: self.n.checked_neg()?,
            d: self.d,
        })
    }

    pub fn add(self, o: Rat) -> Option<Rat> {
        if self.d == o.d {
            return Rat::new(self.n.checked_add(o.n)?, self.d);
        }
        let g = gcd(self.d, o.d);
        let l = self.n.checked_mul(o.d / g)?;
        let r = o.n.checked_mul(self.d / g)?;
        Rat::new(l.checked_add(r)?, self.d.checked_mul(o.d / g)?)
    }

    pub fn mul(self, o: Rat) -> Option<Rat> {
        if self.d == 1 && o.d == 1 {
            return Some(Rat::int(self.n.checked_mul(o.n)?));
        }
        let (g, h) = (gcd(self.n, o.d).max(1), gcd(o.n, self.d).max(1));
        Rat::new(
            (self.n / g).checked_mul(o.n / h)?,
            (self.d / h).checked_mul(o.d / g)?,
        )
    }

    /// One divided by it; none of zero.
    pub fn inverse(self) -> Option<Rat> {
        Rat::new(self.d, self.n)
    }

    pub fn floor(self) -> Rat {
        Rat::int(self.n.div_euclid(self.d))
    }

    pub fn ceiling(self) -> Option<Rat> {
        let f = self.n.div_euclid(self.d);
        Some(Rat::int(if self.n.rem_euclid(self.d) == 0 {
            f
        } else {
            f.checked_add(1)?
        }))
    }

    /// The numbers with nine decimals just below and above its square root,
    /// the same number twice when that is the root; none below zero.
    pub fn root(self) -> Option<(Rat, Rat)> {
        const SCALE: i128 = 1_000_000_000;
        if self.n < 0 {
            return None;
        }
        // √(n/d) is √(n·d)/d.
        let square = self.n.checked_mul(self.d)?;
        let exact = square.isqrt();
        if exact * exact == square {
            let r = Rat::new(exact, self.d)?;
            return Some((r, r));
        }
        let low = square.checked_mul(SCALE * SCALE)?.isqrt();
        let d = self.d.checked_mul(SCALE)?;
        Some((Rat::new(low, d)?, Rat::new(low + 1, d)?))
    }

    /// As the IR writes a decimal: `26.5`, `-3`; a fraction whose decimals
    /// do not end as `10/3`.
    pub fn text(self) -> String {
        let (mut d, mut twos, mut fives) = (self.d, 0u32, 0u32);
        while d % 2 == 0 {
            d /= 2;
            twos += 1;
        }
        while d % 5 == 0 {
            d /= 5;
            fives += 1;
        }
        let k = twos.max(fives);
        let count = (d == 1)
            .then(|| 10i128.checked_pow(k))
            .flatten()
            .and_then(|s| self.n.checked_mul(s / self.d));
        let Some(count) = count else {
            return format!("{}/{}", self.n, self.d);
        };
        if k == 0 {
            return count.to_string();
        }
        let sign = if count < 0 { "-" } else { "" };
        let digits = format!("{:0>1$}", count.unsigned_abs(), k as usize + 1);
        let (whole, part) = digits.split_at(digits.len() - k as usize);
        format!("{sign}{whole}.{part}")
    }
}

impl Ord for Rat {
    fn cmp(&self, o: &Rat) -> Ordering {
        if self.d == o.d {
            return self.n.cmp(&o.n);
        }
        if let (Some(l), Some(r)) = (self.n.checked_mul(o.d), o.n.checked_mul(self.d)) {
            return l.cmp(&r);
        }
        // Too large to cross-multiply: whole parts, then the rests turned
        // over, as Euclid's algorithm goes.
        let whole = |x: &Rat| (x.n.div_euclid(x.d), x.n.rem_euclid(x.d));
        let ((a, ra), (b, rb)) = (whole(self), whole(o));
        a.cmp(&b).then_with(|| match (ra, rb) {
            (0, 0) => Ordering::Equal,
            (0, _) => Ordering::Less,
            (_, 0) => Ordering::Greater,
            _ => Rat { n: o.d, d: rb }.cmp(&Rat { n: self.d, d: ra }),
        })
    }
}

impl PartialOrd for Rat {
    fn partial_cmp(&self, o: &Rat) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// An end of an interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    Below,
    At(Rat),
    Above,
}

/// The numbers from one end to the other, both included: what is known of a
/// number that is not, or not wholly, known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub lo: End,
    pub hi: End,
}

impl Span {
    pub const ANY: Span = Span {
        lo: End::Below,
        hi: End::Above,
    };

    pub fn at(r: Rat) -> Span {
        Span {
            lo: End::At(r),
            hi: End::At(r),
        }
    }

    pub fn from(lo: Option<Rat>, hi: Option<Rat>) -> Span {
        Span {
            lo: lo.map_or(End::Below, End::At),
            hi: hi.map_or(End::Above, End::At),
        }
    }

    /// The one number it holds.
    pub fn point(self) -> Option<Rat> {
        match (self.lo, self.hi) {
            (End::At(a), End::At(b)) if a == b => Some(a),
            _ => None,
        }
    }

    pub fn hull(self, o: Span) -> Span {
        Span {
            lo: self.lo.min(o.lo),
            hi: self.hi.max(o.hi),
        }
    }

    /// The least, or the largest, of a number of each.
    pub fn extreme(self, o: Span, largest: bool) -> Span {
        if largest {
            Span {
                lo: self.lo.max(o.lo),
                hi: self.hi.max(o.hi),
            }
        } else {
            Span {
                lo: self.lo.min(o.lo),
                hi: self.hi.min(o.hi),
            }
        }
    }

    pub fn neg(self) -> Option<Span> {
        let turn = |e| {
            Some(match e {
                End::Below => End::Above,
                End::Above => End::Below,
                End::At(r) => End::At(r.neg()?),
            })
        };
        Some(Span {
            lo: turn(self.hi)?,
            hi: turn(self.lo)?,
        })
    }

    pub fn add(self, o: Span) -> Option<Span> {
        let end = |a, b| {
            Some(match (a, b) {
                (End::At(a), End::At(b)) => End::At(a.add(b)?),
                (End::At(_), e) | (e, _) => e,
            })
        };
        Some(Span {
            lo: end(self.lo, o.lo)?,
            hi: end(self.hi, o.hi)?,
        })
    }

    pub fn mul(self, o: Span) -> Option<Span> {
        // Nothing times a number, however large, is nothing.
        let end = |a: End, b: End| {
            let sign = |e: End| match e {
                End::Below => -1,
                End::At(r) => r.sign(),
                End::Above => 1,
            };
            Some(match (a, b) {
                (End::At(a), End::At(b)) => End::At(a.mul(b)?),
                (a, b) => match sign(a) * sign(b) {
                    0 => End::At(Rat::ZERO),
                    1 => End::Above,
                    _ => End::Below,
                },
            })
        };
        if let (Some(a), Some(b)) = (self.point(), o.point()) {
            return Some(Span::at(a.mul(b)?));
        }
        let ends = [
            end(self.lo, o.lo)?,
            end(self.lo, o.hi)?,
            end(self.hi, o.lo)?,
            end(self.hi, o.hi)?,
        ];
        Some(Span {
            lo: ends.into_iter().min()?,
            hi: ends.into_iter().max()?,
        })
    }

    pub fn has_zero(self) -> bool {
        self.lo <= End::At(Rat::ZERO) && End::At(Rat::ZERO) <= self.hi
    }

    /// One divided by each number; none when it may be zero.
    pub fn inverse(self) -> Option<Span> {
        if self.has_zero() {
            return None;
        }
        let turn = |e| match e {
            End::At(r) => r.inverse().map(End::At),
            End::Below | End::Above => Some(End::At(Rat::ZERO)),
        };
        Some(Span {
            lo: turn(self.hi)?,
            hi: turn(self.lo)?,
        })
    }

    pub fn abs(self) -> Option<Span> {
        let zero = End::At(Rat::ZERO);
        Some(if self.lo >= zero {
            self
        } else if self.hi <= zero {
            self.neg()?
        } else {
            Span {
                lo: zero,
                hi: self.neg()?.hi.max(self.hi),
            }
        })
    }

    /// Each end by a function that never decreases.
    pub fn each(self, f: impl Fn(Rat) -> Option<Rat>) -> Option<Span> {
        let end = |e| match e {
            End::At(r) => f(r).map(End::At),
            e => Some(e),
        };
        Some(Span {
            lo: end(self.lo)?,
            hi: end(self.hi)?,
        })
    }

    /// As a result says it: the number, or `at least 3`, `from 3 to 5`.
    pub fn text(self) -> Option<String> {
        Some(match (self.lo, self.hi) {
            (End::At(a), End::At(b)) if a == b => a.text(),
            (End::At(a), End::At(b)) => format!("from {} to {}", a.text(), b.text()),
            (End::At(a), _) => format!("at least {}", a.text()),
            (_, End::At(b)) => format!("at most {}", b.text()),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(t: &str) -> Rat {
        Rat::parse(t).unwrap_or_else(|| panic!("{t}"))
    }

    #[test]
    fn numbers_read_and_written_exactly() {
        for (t, w) in [
            ("28", "28"),
            ("-0.050", "-0.05"),
            ("26.5", "26.5"),
            ("2.5e3", "2500"),
            ("1E-3", "0.001"),
            ("0.1", "0.1"),
        ] {
            assert_eq!(r(t).text(), w);
        }
        for t in ["", "-", "1.", ".5", "1x", "NaN", "1e999999999"] {
            assert_eq!(Rat::parse(t), None, "{t}");
        }
        assert_eq!(
            r("10").mul(r("3").inverse().unwrap()).unwrap().text(),
            "10/3"
        );
        assert_eq!(r("0.1").add(r("0.2")), Some(r("0.3")));
    }

    #[test]
    fn numbers_too_large_to_multiply_still_compare() {
        let big = |n, d| Rat::new(n, d).unwrap();
        let (a, b) = (
            big(i128::MAX - 1, i128::MAX),
            big(i128::MAX - 2, i128::MAX - 1),
        );
        assert_eq!(a.cmp(&b), Ordering::Greater);
        assert_eq!(b.cmp(&a), Ordering::Less);
        assert_eq!(a.neg().unwrap().cmp(&b), Ordering::Less);
        assert_eq!(
            a.mul(r("3")).is_none(),
            a.add(a).is_none() && a.mul(r("3")).is_none()
        );
    }

    #[test]
    fn spans_hold_every_result() {
        let s = |a: i64, b: i64| Span::from(Some(Rat::int(a)), Some(Rat::int(b)));
        let (x, y) = (s(-3, 2), s(-1, 4));
        for a in -3..=2i64 {
            for b in -1..=4i64 {
                let has = |s: Span, v: i64| {
                    let v = End::At(Rat::int(v));
                    s.lo <= v && v <= s.hi
                };
                assert!(has(x.add(y).unwrap(), a + b));
                assert!(has(x.mul(y).unwrap(), a * b));
                assert!(has(x.abs().unwrap(), a.abs()));
                assert!(has(x.extreme(y, true), a.max(b)));
            }
        }
        let above = Span::from(Some(Rat::int(2)), None);
        assert_eq!(above.mul(s(0, 0)).unwrap().point(), Some(Rat::ZERO));
        assert_eq!(above.inverse().unwrap().text().unwrap(), "from 0 to 0.5");
        assert!(x.inverse().is_none());
        let (lo, hi) = r("2").root().unwrap();
        assert!(lo.mul(lo).unwrap() < r("2") && r("2") < hi.mul(hi).unwrap());
        assert_eq!(r("2.25").root(), Some((r("1.5"), r("1.5"))));
    }
}
