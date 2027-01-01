//! Measures with decimals (`measure in metres with 2 decimals`, step 49):
//! the canonical model keeps values as written (`2.40`), and its range in
//! counts of the resolution (`from 0.6 to 30` is 60 to 3000). [`lower`]
//! turns them into whole numbers for the gate, the evaluator and the
//! generators: the unit becomes the resolution (a hundredth of a metre),
//! and every value written next to such a measure becomes a count of it.
//! What it cannot place is left a decimal, which the gate refuses, so a
//! value is never silently read at the wrong scale.

use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

use crate::ir::Model;

impl crate::ir::Range {
    /// `from MIN to MAX`: whole bounds, both included.
    pub const fn whole(min: i64, max: i64) -> Self {
        Self {
            min,
            max,
            decimals: None,
            min_excluded: false,
            max_excluded: false,
            unbounded: None,
        }
    }

    /// Whether the range has a lower bound (`at most 1` has none).
    pub fn has_min(&self) -> bool {
        self.unbounded != Some(crate::ir::RangeSide::Below)
    }

    /// Whether the range has an upper bound (`at least 0` has none).
    pub fn has_max(&self) -> bool {
        self.unbounded != Some(crate::ir::RangeSide::Above)
    }

    /// Whether the bounds are whole numbers (or counts of a measure's
    /// resolution), both written and both included: an integer's range.
    pub fn is_whole(&self) -> bool {
        self.decimals.is_none()
            && !self.min_excluded
            && !self.max_excluded
            && self.unbounded.is_none()
    }

    /// The whole numbers the range holds, as the gate reads it
    /// (`Qed.Ranges.ofRange`): its bounds rounded inwards, an excluded
    /// bound that is whole left out. `greater than 0 and less than 1`
    /// holds none (the smallest above the largest). A missing bound is the
    /// end of 64-bit integers.
    pub fn whole_bounds(&self) -> (i64, i64) {
        let s = 10i64.pow(self.decimals.unwrap_or(0) as u32);
        let lo = if self.has_min() {
            -((-self.min).div_euclid(s))
                + i64::from(self.min_excluded && self.min.rem_euclid(s) == 0)
        } else {
            i64::MIN
        };
        let hi = if self.has_max() {
            self.max.div_euclid(s) - i64::from(self.max_excluded && self.max.rem_euclid(s) == 0)
        } else {
            i64::MAX
        };
        (lo, hi)
    }

    /// The bounds as counts of `10^-scale` (`scale` at least the range's
    /// own decimals): ranges of different decimals compared. A missing
    /// bound is the end of 128-bit integers.
    pub fn at_scale(&self, scale: u32) -> (i128, i128) {
        let f = 10i128.pow(scale.saturating_sub(self.decimals.unwrap_or(0) as u32));
        (
            if self.has_min() {
                i128::from(self.min) * f
            } else {
                i128::MIN
            },
            if self.has_max() {
                i128::from(self.max) * f
            } else {
                i128::MAX
            },
        )
    }

    /// Whether the whole number `v` lies in the range.
    pub fn holds_whole(&self, v: i64) -> bool {
        let (lo, hi) = self.whole_bounds();
        lo <= v && v <= hi
    }

    /// A bound as a number is written (`0.05`, `-40`): `count` of the
    /// range's own decimals, or of `resolution` (a measure's decimals).
    pub fn number(&self, count: i64, resolution: Option<i64>) -> String {
        text(count, self.decimals.or(resolution).unwrap_or(0) as u32)
    }

    /// The range as the language writes it: `from 0.6 to 30`, `greater
    /// than 0 and at most 1`, `at least 0 and less than 1`, `greater than
    /// 0 and less than 1`, or one bound, `at least 0`, `less than 1`;
    /// negative bounds as `negative 40`.
    pub fn text(&self, resolution: Option<i64>) -> String {
        let n = |v: i64| {
            let t = self.number(v.abs(), resolution);
            if v < 0 { format!("negative {t}") } else { t }
        };
        let low = if self.min_excluded {
            format!("greater than {}", n(self.min))
        } else {
            format!("at least {}", n(self.min))
        };
        let high = if self.max_excluded {
            format!("less than {}", n(self.max))
        } else {
            format!("at most {}", n(self.max))
        };
        match (self.has_min(), self.has_max()) {
            (true, false) => low,
            (false, true) => high,
            _ if !self.min_excluded && !self.max_excluded => {
                format!("from {} to {}", n(self.min), n(self.max))
            }
            _ => format!("{low} and {high}"),
        }
    }
}

/// `text` (`12`, `0.6`, `2.40`) as a count of `10^-decimals`; none if it
/// has more decimals than that (`2.405` with 2), or is too large.
pub fn count(text: &str, decimals: u32) -> Option<i64> {
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let fraction = fraction.trim_end_matches('0');
    if fraction.len() > decimals as usize
        || whole.is_empty()
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !fraction.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let digits = format!("{whole}{fraction:0<width$}", width = decimals as usize);
    digits.parse().ok()
}

/// A count of `10^-decimals` as the language writes it: `60` with 2 is
/// `0.6`, `3000` is `30`.
pub fn text(count: i64, decimals: u32) -> String {
    let scale = 10i64.pow(decimals);
    let (whole, fraction) = (
        count.unsigned_abs() / scale as u64,
        count.unsigned_abs() % scale as u64,
    );
    let sign = if count < 0 { "-" } else { "" };
    if fraction == 0 {
        return format!("{sign}{whole}");
    }
    let f = format!("{fraction:0>width$}", width = decimals as usize);
    format!("{sign}{whole}.{}", f.trim_end_matches('0'))
}

/// Where a value sits: a literal, an expression of known scale, or one
/// whose scale is unknown (and whether it reads a measure with decimals).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scale {
    Literal,
    Known(u32),
    Unknown { decimals: bool },
}

struct Lowering {
    /// Attributes with decimals, by identifier.
    decimals: BTreeMap<String, u32>,
    /// The decimals of each operation's parameters, in order, and of its
    /// result (0: none).
    operations: BTreeMap<String, (Vec<u32>, u32)>,
}

/// Parameters with decimals in scope, by name.
type Params = BTreeMap<String, u32>;

fn param_decimals(p: &crate::ir::Parameter) -> u32 {
    p.decimals.unwrap_or(0) as u32
}

/// The model with measures with decimals as whole numbers (see the module).
pub fn lower(model: &Model) -> Model {
    let decimals: BTreeMap<String, u32> = model
        .classes
        .iter()
        .flat_map(|c| c.attrs.iter())
        .filter_map(|a| a.decimals.map(|d| (a.id.clone(), d as u32)))
        .collect();
    let operations: BTreeMap<String, (Vec<u32>, u32)> = model
        .operations
        .iter()
        .map(|o| {
            (
                o.id.clone(),
                (
                    o.params.iter().map(param_decimals).collect(),
                    param_decimals(&o.result),
                ),
            )
        })
        .collect();
    let mut json = serde_json::to_value(model).expect("the IR serializes");
    if decimals.is_empty() && !has_param_decimals(&json) {
        return model.clone();
    }
    let l = Lowering {
        decimals,
        operations,
    };
    l.walk(&mut json, &Params::new());
    let mut m: Model = serde_json::from_value(json).expect("lowering keeps the IR's shape");
    // The values of a scenario's steps, as the event's parameters are (those
    // given to attributes are assignments, placed above).
    for s in &mut m.scenarios {
        let class = m.classes.iter().find(|c| c.id == s.class);
        let Some(sm) = class.and_then(|c| c.statemachine.as_ref()) else {
            continue;
        };
        for step in &mut s.steps {
            let of = sm.transitions.iter().find(|t| t.event.name == step.event);
            for a in &mut step.args {
                let p = of.and_then(|t| t.event.params.iter().find(|p| p.name == a.name));
                if let Some(d) = p.and_then(|p| p.decimals) {
                    a.value = scaled_expr(&a.value, d as u32);
                }
            }
        }
    }
    // The values of examples, as the parameters and the result are.
    for x in &mut m.examples {
        let of = m
            .operations
            .iter()
            .find(|o| Some(&o.id) == x.operation.as_ref());
        let Some(op) = of else { continue };
        for e in &mut x.examples {
            for a in &mut e.args {
                let p = op.params.iter().find(|p| p.name == a.name);
                if let Some(d) = p.and_then(|p| p.decimals) {
                    for v in &mut a.items {
                        *v = scaled_expr(v, d as u32);
                    }
                }
            }
            if let (Some(v), Some(d)) = (&mut e.answer, op.result.decimals) {
                *v = scaled_expr(v, d as u32);
            }
        }
    }
    for a in m.classes.iter_mut().flat_map(|c| c.attrs.iter_mut()) {
        let Some(d) = a.decimals else { continue };
        if let Some(u) = &mut a.unit {
            u.name = format!("{} with {d} decimals", u.name);
            u.denominator *= 10i64.pow(d as u32);
            let g = gcd(u.numerator, u.denominator);
            u.numerator /= g;
            u.denominator /= g;
        }
        if let Some(v) = &a.initial {
            a.initial = Some(scaled_expr(v, d as u32));
        }
    }
    m
}

/// Whether a parameter anywhere has decimals (`{"capacity", "decimals": N}`).
fn has_param_decimals(v: &Value) -> bool {
    match v {
        Value::Array(items) => items.iter().any(has_param_decimals),
        Value::Object(o) => {
            (o.contains_key("capacity") && o.get("decimals").is_some_and(|d| !d.is_null()))
                || o.values().any(has_param_decimals)
        }
        _ => false,
    }
}

/// A parameter (`{"capacity", "decimals", "unit", …}`) with decimals: its
/// unit becomes its resolution, as an attribute's.
fn parameter(o: &mut Map<String, Value>) {
    if !o.contains_key("capacity") {
        return;
    }
    let Some(d) = o.get("decimals").and_then(Value::as_i64) else {
        return;
    };
    let Some(Value::Object(u)) = o.get_mut("unit") else {
        return;
    };
    resolution(u, d);
}

/// The unit `u` made its resolution with `d` decimals: a `10^-d` of it,
/// named for its decimals.
fn resolution(u: &mut Map<String, Value>, d: i64) {
    rescale(u, d);
    let name = u
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    u.insert("name".into(), json!(format!("{name} with {d} decimals")));
}

/// The size of the unit `u` divided by `10^d`; its name kept (a number
/// written with its unit is named as written in messages).
fn rescale(u: &mut Map<String, Value>, d: i64) {
    let num = u.get("numerator").and_then(Value::as_i64).unwrap_or(1);
    let den = u.get("denominator").and_then(Value::as_i64).unwrap_or(1) * 10i64.pow(d as u32);
    let g = gcd(num, den);
    u.insert("numerator".into(), json!(num / g));
    u.insert("denominator".into(), json!(den / g));
}

/// The parameters an element brings into scope: an operation's, or those of
/// a transition's event.
fn scope_of(o: &Map<String, Value>, outer: &Params) -> Option<Params> {
    let params = o
        .get("params")
        .or_else(|| o.get("event").and_then(|e| e.get("params")))?
        .as_array()?;
    let mut scope = outer.clone();
    for p in params {
        let (Some(name), d) = (
            p.get("name").and_then(Value::as_str),
            p.get("decimals").and_then(Value::as_i64).unwrap_or(0),
        ) else {
            continue;
        };
        scope.insert(name.to_string(), d as u32);
    }
    Some(scope)
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a.abs().max(1)
    } else {
        gcd(b, a % b)
    }
}

/// A literal at scale `d`: a whole number when exact, else the decimal as
/// written (refused by the gate).
fn scaled_expr(e: &crate::ir::Expr, d: u32) -> crate::ir::Expr {
    let v = serde_json::to_value(e).expect("the IR serializes");
    serde_json::from_value(scaled(&v, d).unwrap_or(v)).expect("an expression")
}

/// The literal `e` (`{"IntLit": …}`, `{"DecimalLit": …}`) at scale `d`.
fn scaled(e: &Value, d: u32) -> Option<Value> {
    let (negative, text) = literal(e)?;
    let n = count(&text, d)?;
    Some(json!({"IntLit": {"value": if negative { -n } else { n }}}))
}

/// A number written as a literal: its sign and digits.
fn literal(e: &Value) -> Option<(bool, String)> {
    if let Some(v) = e.pointer("/IntLit/value").and_then(Value::as_i64) {
        return Some((v < 0, v.unsigned_abs().to_string()));
    }
    let t = e.pointer("/DecimalLit/value").and_then(Value::as_str)?;
    Some(match t.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, t.to_string()),
    })
}

/// A literal the gate refuses: a decimal (when no scale can be found for it).
fn unplaced(e: &Value) -> Option<Value> {
    let (negative, text) = literal(e)?;
    let text = if text.contains('.') {
        text
    } else {
        format!("{text}.0")
    };
    Some(json!({"DecimalLit": {"value": if negative { format!("-{text}") } else { text }}}))
}

impl Lowering {
    fn of(&self, id: Option<&Value>) -> Option<u32> {
        id.and_then(Value::as_str)
            .and_then(|i| self.decimals.get(i).copied())
    }

    fn scale(&self, e: &Value, params: &Params) -> Scale {
        let Some((tag, body)) = e.as_object().and_then(|o| o.iter().next()) else {
            return Scale::Unknown { decimals: false };
        };
        let known = |d: Option<u32>| match d {
            Some(d) => Scale::Known(d),
            None => Scale::Known(0),
        };
        match tag.as_str() {
            "IntLit" | "DecimalLit" => Scale::Literal,
            "AttrRef" | "Before" => known(self.of(body.get("attr"))),
            "ParamRef" => known(
                body.get("name")
                    .and_then(Value::as_str)
                    .and_then(|n| params.get(n).copied()),
            ),
            // A number written with its unit (`1.8 square metres`) is placed
            // as a number is; a conversion is in the unit converted to,
            // which has no decimals.
            "Convert" if is_quantity(body) => Scale::Literal,
            "Convert" => Scale::Known(0),
            "Invoke" => known(
                body.get("operation")
                    .and_then(Value::as_str)
                    .and_then(|o| self.operations.get(o))
                    .map(|(_, r)| *r),
            ),
            "Member" => known(self.of(body.get("attr"))),
            "Sum" | "Extreme" => known(self.of(body.get("list"))),
            "Count" | "Length" => Scale::Known(0),
            "Unary" => self.scale(&body["operand"], params),
            "Choice" => self.join(
                self.scale(&body["chosen"], params),
                self.scale(&body["other"], params),
            ),
            "Binary" => {
                let (l, r) = (
                    self.scale(&body["lhs"], params),
                    self.scale(&body["rhs"], params),
                );
                match body["op"].as_str() {
                    Some("Add" | "Sub") => self.join(l, r),
                    Some("Mul") => match (l, r) {
                        (Scale::Known(a), Scale::Known(b)) => Scale::Known(a + b),
                        // A count times a number (`the pupils times 1.8
                        // square metres`): placed through its number.
                        (Scale::Known(0), Scale::Literal) | (Scale::Literal, Scale::Known(0)) => {
                            Scale::Literal
                        }
                        (Scale::Known(a), Scale::Literal) | (Scale::Literal, Scale::Known(a))
                            if !is_decimal(&body["lhs"]) && !is_decimal(&body["rhs"]) =>
                        {
                            Scale::Known(a)
                        }
                        (Scale::Literal, Scale::Literal) => Scale::Literal,
                        _ => Scale::Unknown {
                            decimals: self.mentions(e),
                        },
                    },
                    _ => Scale::Known(0),
                }
            }
            _ => Scale::Unknown {
                decimals: self.mentions(e),
            },
        }
    }

    fn join(&self, a: Scale, b: Scale) -> Scale {
        match (a, b) {
            (Scale::Literal, x) | (x, Scale::Literal) => x,
            (Scale::Known(x), Scale::Known(y)) if x == y => Scale::Known(x),
            (Scale::Unknown { decimals: p }, Scale::Unknown { decimals: q }) => {
                Scale::Unknown { decimals: p || q }
            }
            // Different scales: left for the gate's unit check.
            (Scale::Known(x), Scale::Known(_)) => Scale::Known(x),
            (Scale::Known(x), _) | (_, Scale::Known(x)) => Scale::Unknown { decimals: x > 0 },
        }
    }

    /// Whether `e` reads a measure with decimals anywhere.
    fn mentions(&self, e: &Value) -> bool {
        match e {
            Value::String(s) => self.decimals.contains_key(s),
            Value::Array(v) => v.iter().any(|x| self.mentions(x)),
            Value::Object(o) => o.values().any(|x| self.mentions(x)),
            _ => false,
        }
    }

    /// Place the literal `side` next to a value of scale `other`.
    fn place(&self, side: &mut Value, other: Scale) {
        if self.scale(side, &Params::new()) != Scale::Literal {
            return;
        }
        // A sum or difference of numbers: each is placed. A product of a
        // count and a number: the number is placed (the right one of two
        // numbers, so the scale is applied once).
        if let Some(Value::Object(b)) = side.get_mut("Binary") {
            if matches!(b.get("op").and_then(Value::as_str), Some("Add" | "Sub")) {
                for key in ["lhs", "rhs"] {
                    if let Some(x) = b.get_mut(key) {
                        self.place(x, other);
                    }
                }
                return;
            }
            let key = if self.scale(&b["rhs"], &Params::new()) == Scale::Literal {
                "rhs"
            } else {
                "lhs"
            };
            if let Some(x) = b.get_mut(key) {
                self.place(x, other);
            }
            return;
        }
        // A value chosen between numbers: each case is placed, as it would
        // be written alone.
        if let Some(Value::Object(c)) = side.get_mut("Choice") {
            for key in ["chosen", "other"] {
                if let Some(x) = c.get_mut(key) {
                    self.place(x, other);
                }
            }
            return;
        }
        // A number with its unit: the number is placed, and its unit
        // becomes the resolution it is counted in.
        if let Some(Value::Object(c)) = side.get_mut("Convert") {
            let d = match other {
                Scale::Known(d) if d > 0 => d,
                Scale::Unknown { decimals: true } => {
                    if let Some(v) = c.get("value").and_then(unplaced) {
                        c.insert("value".into(), v);
                    }
                    return;
                }
                _ => return,
            };
            match c.get("value").and_then(|v| scaled(v, d)) {
                Some(v) => {
                    c.insert("value".into(), v);
                    if let Some(Value::Object(u)) = c.get_mut("unit") {
                        rescale(u, d as i64);
                    }
                }
                None => {
                    if let Some(v) = c.get("value").and_then(unplaced) {
                        c.insert("value".into(), v);
                    }
                }
            }
            return;
        }
        let new = match other {
            Scale::Known(d) if d > 0 => scaled(side, d).or_else(|| unplaced(side)),
            Scale::Unknown { decimals: true } => unplaced(side),
            _ => None,
        };
        if let Some(v) = new {
            *side = v;
        }
    }

    fn walk(&self, v: &mut Value, params: &Params) {
        match v {
            Value::Array(items) => items.iter_mut().for_each(|x| self.walk(x, params)),
            Value::Object(o) => {
                let inner = scope_of(o, params);
                let params = inner.as_ref().unwrap_or(params);
                o.values_mut().for_each(|x| self.walk(x, params));
                self.binary(o, params);
                self.choice(o, params);
                self.assignment(o);
                self.slot(o);
                self.arguments(o);
                self.results(o);
                parameter(o);
            }
            _ => {}
        }
    }

    /// The arguments of a call (`Invoke`, or a `Call` in an effect):
    /// each at the scale of its parameter.
    fn arguments(&self, o: &mut Map<String, Value>) {
        let body = match o.get_mut("Invoke") {
            Some(Value::Object(b)) => b,
            _ => o,
        };
        let Some((params, _)) = body
            .get("operation")
            .and_then(Value::as_str)
            .and_then(|id| self.operations.get(id))
        else {
            return;
        };
        if let Some(Value::Array(args)) = body.get_mut("args") {
            for (arg, d) in args.iter_mut().zip(params) {
                self.place(arg, Scale::Known(*d));
            }
        }
    }

    /// The results of an operation's cases, at the scale of its result.
    fn results(&self, o: &mut Map<String, Value>) {
        let Some(&(_, d)) = o
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| self.operations.get(id))
        else {
            return;
        };
        if let Some(Value::Array(cases)) = o.get_mut("cases") {
            for c in cases {
                if let Some(r) = c.get_mut("result") {
                    self.place(r, Scale::Known(d));
                }
            }
        }
    }

    /// `{"Choice": {…, chosen, other}}`: a number chosen beside a value
    /// of known scale (`the level if …, otherwise 28 square metres`) is
    /// placed at that scale; a choice between numbers only is placed where
    /// it is used.
    fn choice(&self, o: &mut Map<String, Value>, params: &Params) {
        let Some(Value::Object(c)) = o.get_mut("Choice") else {
            return;
        };
        let scale = self.join(
            self.scale(&c["chosen"], params),
            self.scale(&c["other"], params),
        );
        if scale == Scale::Literal {
            return;
        }
        for key in ["chosen", "other"] {
            if let Some(x) = c.get_mut(key) {
                self.place(x, scale);
            }
        }
    }

    /// `{"Binary": {op, lhs, rhs}}`: a literal beside a measure with
    /// decimals, in a comparison, a sum or a difference.
    fn binary(&self, o: &mut Map<String, Value>, params: &Params) {
        let Some(Value::Object(b)) = o.get_mut("Binary") else {
            return;
        };
        if !matches!(
            b.get("op").and_then(Value::as_str),
            Some("Add" | "Sub" | "Eq" | "Ne" | "Lt" | "Le" | "Gt" | "Ge")
        ) {
            return;
        }
        let (l, r) = (self.scale(&b["lhs"], params), self.scale(&b["rhs"], params));
        if let Some(lhs) = b.get_mut("lhs") {
            self.place(lhs, r);
        }
        if let Some(rhs) = b.get_mut("rhs") {
            self.place(rhs, l);
        }
    }

    /// An assignment (`set the width to 2.4`): `{target, value}`.
    fn assignment(&self, o: &mut Map<String, Value>) {
        let Some(d) = self.of(o.get("target")) else {
            return;
        };
        if let Some(value) = o.get_mut("value") {
            self.place(value, Scale::Known(d));
        }
    }

    /// A value of an instance: `{feature, value: {"DecimalDatum": …}}`.
    fn slot(&self, o: &mut Map<String, Value>) {
        let Some(d) = self.of(o.get("feature")) else {
            return;
        };
        let Some(value) = o.get_mut("value") else {
            return;
        };
        let (negative, text) =
            if let Some(v) = value.pointer("/IntDatum/value").and_then(Value::as_i64) {
                (v < 0, v.unsigned_abs().to_string())
            } else if let Some(t) = value.pointer("/DecimalDatum/value").and_then(Value::as_str) {
                match t.strip_prefix('-') {
                    Some(r) => (true, r.to_string()),
                    None => (false, t.to_string()),
                }
            } else {
                return;
            };
        *value = match count(&text, d) {
            Some(n) => json!({"IntDatum": {"value": if negative { -n } else { n }}}),
            None => {
                json!({"DecimalDatum": {"value": if negative { format!("-{text}") } else { text }}})
            }
        };
    }
}

fn is_decimal(e: &Value) -> bool {
    e.get("DecimalLit").is_some()
}

/// The body of a `Convert` that is a number written with its unit
/// (`1.8 square metres`): a literal, by one.
fn is_quantity(body: &Value) -> bool {
    body.get("factor").and_then(Value::as_i64) == Some(1) && literal(&body["value"]).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_and_texts() {
        assert_eq!(count("2.40", 2), Some(240));
        assert_eq!(count("0.6", 2), Some(60));
        assert_eq!(count("30", 2), Some(3000));
        assert_eq!(count("2.405", 2), None);
        assert_eq!(count("2.400", 2), Some(240));
        assert_eq!(text(60, 2), "0.6");
        assert_eq!(text(3000, 2), "30");
        assert_eq!(text(-245, 2), "-2.45");
    }
}
