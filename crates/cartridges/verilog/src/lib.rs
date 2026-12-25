//! The `verilog` cartridge: synthesisable SystemVerilog (IEEE 1800-2017,
//! synthesisable subset) from the domain model alone, for FPGAs and ASICs.
//!
//! - A package `<model>_pkg` holds the enumerations: the model's own, the
//!   states and events of each class, and the status of an event.
//! - Each class becomes a module: one register per attribute, with the width
//!   its range needs (signed when it can be negative), one state register,
//!   and a status register.
//! - One event per clock cycle, chosen by the `ev` input; each parameter is
//!   a signed 32-bit input, checked against its range.
//! - The next values are computed in 32-bit signed arithmetic, which the gate
//!   proves cannot overflow (rule `R.Overflow`), and truncated to the
//!   register width, which the gate proves lossless (rule `R.EffectRange`).
//! - An event is transactional: if the result would break a range or a rule,
//!   the registers keep their values and the status says so.
//! - Ranges and rules are also SystemVerilog assertions (outside synthesis),
//!   so simulation and formal tools check them on the real design.
//! - Each branch carries the id of the transition it implements.

use std::cell::RefCell;
use std::collections::BTreeSet;

use qed_cartridge_api::bounded::Range;
use qed_cartridge_api::bounded::{
    self, BoundedClass, BoundedQuery, Event, INT32_MAX, INT32_MIN, Kind, unsupported, words,
    words_num,
};
use qed_cartridge_api::procedure::{self, Operator, Value, lower};
use qed_cartridge_api::rewrite;
use qed_cartridge_api::rust::snake;
use qed_cartridge_api::targets::{self, Outcome};
use qed_cartridge_api::{Cartridge, CartridgeError, Emitter, Input, doc};
use qed_model::ir::{Attribute, Expr, Model, Parameter};

mod modules;
mod syntax;

use syntax::{
    BinaryOperator, Design, EnumDeclaration, EnumValue, Statement, Sv, UnaryOperator, Unit, all,
    atom, binary, comment_text, paren, print_unit, signed, sized, unary,
};

pub struct Verilog;

impl Cartridge for Verilog {
    fn id(&self) -> &'static str {
        "verilog"
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    fn profiles(&self) -> &'static [&'static str] {
        &["hardware"]
    }
    fn generate(&self, input: &Input<'_>, out: &mut Emitter) -> Result<(), CartridgeError> {
        let bounded = bounded::classes(input.model, targets::systemverilog())?;
        let queries = bounded::queries(input.model, targets::systemverilog())?;
        let g = Gen::new(input.model, &bounded, queries)?;
        // What hardware cannot hold is refused with its element, before the
        // transformation meets it.
        for c in &g.classes {
            g.rule_checks(c, "")?;
        }
        let mut made = g.made()?.units.into_iter();
        let package = made.next().ok_or_else(|| missing("package"))?;
        out.emit(format!("{}_pkg.sv", g.prefix), print_unit(&package)?)?;
        for c in &g.classes {
            // The transformation makes the module, but for its events, its
            // queries and its formal section, added here until they are made
            // there too.
            let Some(Unit::Module {
                banner,
                name,
                ports,
                items,
            }) = made.next()
            else {
                return Err(missing(&c.prefix));
            };
            let unit = Unit::Module {
                banner,
                name,
                ports,
                items: g.items(c, items)?,
            };
            out.emit(format!("{}.sv", c.prefix), print_unit(&unit)?)?;
        }
        Ok(())
    }
}

/// Said of a file the transformation did not make.
fn missing(name: &str) -> CartridgeError {
    CartridgeError::Transformation(format!("verilog: no unit for `{name}`"))
}

/// The files as the hand-written builder of this crate writes them, by
/// name: the oracle `model/transformations/verilog.tuml` is checked against
/// (`tests/generate.rs`), until the transformation alone is trusted.
pub fn hand_written(model: &Model) -> Result<Vec<(String, String)>, CartridgeError> {
    let bounded = bounded::classes(model, targets::systemverilog())?;
    let queries = bounded::queries(model, targets::systemverilog())?;
    let g = Gen::new(model, &bounded, queries)?;
    let mut files = vec![(format!("{}_pkg.sv", g.prefix), g.package()?)];
    for c in &g.classes {
        files.push((format!("{}.sv", c.prefix), g.module(c)?));
    }
    Ok(files)
}

/// Names every generated module declares itself: model names must not take
/// them. The words of the language are in `model/targets/systemverilog.tuml`.
const PORTS: &[&str] = &["clk", "rst", "ev", "status", "accepted", "rules_ok"];

/// A name as an identifier, escaped like a reserved word of
/// `model/targets/systemverilog.tuml` if it is one, or one of `PORTS`.
fn ident(name: &str) -> String {
    let target = targets::systemverilog();
    if PORTS.contains(&name) {
        format!("{name}{}", target.escape_suffix.as_deref().unwrap_or("_"))
    } else {
        targets::escape(target, name)
    }
}

fn upper(name: &str) -> String {
    snake(name).to_ascii_uppercase()
}

/// Bits for an enumeration of `n` values.
fn enum_bits(n: usize) -> u32 {
    let mut w = 1;
    while (1usize << w) < n {
        w += 1;
    }
    w
}

/// The register for a range: width, signedness, and the range the register
/// itself can hold.
fn register(r: &Range) -> (u32, bool, i64, i64) {
    if r.min >= 0 {
        let mut w = 1;
        while (1i64 << w) - 1 < r.max {
            w += 1;
        }
        (w, false, 0, (1i64 << w) - 1)
    } else {
        let mut w = 2;
        while -(1i64 << (w - 1)) > r.min || (1i64 << (w - 1)) - 1 < r.max {
            w += 1;
        }
        (w, true, -(1i64 << (w - 1)), (1i64 << (w - 1)) - 1)
    }
}

/// A 32-bit signed literal, and whether it is a single operand.
fn lit32(v: i64) -> (String, bool) {
    if v == INT32_MIN {
        ("(-32'sd2147483647 - 32'sd1)".to_string(), true)
    } else if v < 0 {
        (format!("-32'sd{}", v.unsigned_abs()), false)
    } else {
        (format!("32'sd{v}"), true)
    }
}

/// A literal stored in a register of `w` bits.
fn lit_w(v: i64, w: u32, signed: bool) -> String {
    match (signed, v < 0) {
        (false, _) => format!("{w}'d{v}"),
        (true, false) => format!("{w}'sd{v}"),
        (true, true) => format!("-{w}'sd{}", v.unsigned_abs()),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Ty {
    Int,
    Bool,
    Enum(String),
}

fn ty(k: &Kind) -> Ty {
    match k {
        Kind::IntKind { .. } => Ty::Int,
        Kind::BoolKind => Ty::Bool,
        Kind::EnumKind { enumeration: e } => Ty::Enum(e.clone()),
    }
}

/// What a register holds: an attribute, or, for a list (stored as one
/// register per position and a count, `model/targets/systemverilog.tuml`),
/// its count or one of its positions.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Role {
    Value,
    Count { list: String },
    Slot { list: String, position: i64 },
}

/// The register of an attribute, or of a list's count or position.
struct Reg<'a> {
    attr: &'a Attribute,
    /// The kind of the value (of the element, for a position).
    kind: Kind,
    /// The initial value; absent for a list, which starts empty.
    initial: Option<&'a Expr>,
    role: Role,
    /// The output port holding it; the next value is `<name>_d`.
    name: String,
    /// `logic [10:0]`, `logic signed [7:0]`, `logic`, `alarm_t`.
    decl: String,
    /// Width, signedness and the bounds the register itself can hold.
    width: u32,
    signed: bool,
    lo: i64,
    hi: i64,
}

/// A register for a value of this kind.
fn reg<'a>(
    attr: &'a Attribute,
    kind: Kind,
    initial: Option<&'a Expr>,
    role: Role,
    name: String,
    g: &Gen<'_>,
) -> Reg<'a> {
    let (decl, width, signed, lo, hi) = match &kind {
        Kind::IntKind { range: r } => {
            let (width, signed, lo, hi) = register(r);
            (
                format!(
                    "logic {}[{}:0]",
                    if signed { "signed " } else { "" },
                    width - 1
                ),
                width,
                signed,
                lo,
                hi,
            )
        }
        Kind::BoolKind => ("logic".to_string(), 1, false, 0, 1),
        Kind::EnumKind { enumeration: e } => (g.q(g.enum_type(e)), 0, false, 0, 0),
    };
    Reg {
        attr,
        kind,
        initial,
        role,
        name,
        decl,
        width,
        signed,
        lo,
        hi,
    }
}

struct ClassGen<'a> {
    b: &'a BoundedClass<'a>,
    prefix: String,
    regs: Vec<Reg<'a>>,
    /// The state register and its type, when the class has a state machine.
    state: Option<(String, String)>,
    event_type: String,
}

/// The output port of a query: its name.
fn query_name(q: &BoundedQuery<'_>) -> String {
    ident(&snake(&q.query.name))
}

/// The input port of a query's parameter: `<query>_<parameter>`.
fn query_port(q: &BoundedQuery<'_>, param: &str) -> String {
    ident(&format!("{}_{}", snake(&q.query.name), snake(param)))
}

/// The most elements of a list of the class.
fn capacity(c: &ClassGen<'_>, list: &str) -> i64 {
    c.b.values
        .iter()
        .find(|v| v.attr.id == list)
        .and_then(|v| v.capacity)
        .unwrap_or(0)
}

/// A register read as a value: integers in 32-bit signed arithmetic.
fn read_reg_tree(r: &Reg<'_>, suffix: &str) -> (Sv, Ty, bool) {
    let name = format!("{}{suffix}", r.name);
    match &r.kind {
        Kind::IntKind { .. } if r.signed => (sized("32", atom(name)), Ty::Int, true),
        Kind::IntKind { .. } => (signed(sized("32", atom(name))), Ty::Int, true),
        k => (atom(name), ty(k), true),
    }
}

impl ClassGen<'_> {
    /// The register with this role: an attribute, a list's count or one of
    /// its positions.
    fn reg(&self, role: &Role, attr: &str, element: &str) -> Result<&Reg<'_>, CartridgeError> {
        self.regs
            .iter()
            .find(|r| r.role == *role && (r.role != Role::Value || r.attr.id == attr))
            .ok_or_else(|| unsupported(element, format!("{attr} is not stored")))
    }

    /// The transitions of the class, numbered from 1 in the order of the
    /// events (0: none), and the width of that number.
    fn transition_bits(&self) -> u32 {
        let n: usize = self.b.events.iter().map(|e| e.transitions.len()).sum();
        enum_bits(n + 1)
    }

    fn state_literal(&self, id: &str) -> String {
        let m = self.b.machine.unwrap();
        format!(
            "{}_{}_{}",
            self.prefix.to_ascii_uppercase(),
            upper(&m.name),
            upper(self.b.state_name(id))
        )
    }

    fn event_literal(&self, e: Option<&Event<'_>>) -> String {
        format!(
            "{}_EV_{}",
            self.prefix.to_ascii_uppercase(),
            e.map_or("NONE".to_string(), |e| upper(&e.name))
        )
    }

    /// The input port of a parameter: `<event>_<parameter>`.
    fn param_port(&self, e: &Event<'_>, p: &Parameter) -> String {
        ident(&format!("{}_{}", snake(&e.name), snake(&p.name)))
    }
}

struct Gen<'a> {
    model: &'a Model,
    prefix: String,
    classes: Vec<ClassGen<'a>>,
    /// What each event does (`model/transformations/procedures.tuml`).
    /// and the classes' rules as values, rewritten for SystemVerilog.
    procedures: procedure::Procedures,
    /// The queries of the classes' lists (step 24).
    queries: Vec<BoundedQuery<'a>>,
    /// Names in scope besides an event's parameters: a query's, with their
    /// port and type, while its selection is printed.
    names: RefCell<Vec<(String, String, Ty)>>,
}

impl<'a> Gen<'a> {
    fn new(
        model: &'a Model,
        bounded: &'a [BoundedClass<'a>],
        queries: Vec<BoundedQuery<'a>>,
    ) -> Result<Gen<'a>, CartridgeError> {
        let procedures = procedure::procedures(model, targets::systemverilog())?;
        let mut g = Gen {
            model,
            prefix: snake(&model.name),
            classes: Vec::new(),
            procedures,
            queries,
            names: RefCell::new(Vec::new()),
        };
        for b in bounded {
            let c = g.class(b);
            g.classes.push(c);
        }
        g.check_unique()?;
        Ok(g)
    }

    fn class(&self, b: &'a BoundedClass<'a>) -> ClassGen<'a> {
        let prefix = snake(&b.class.name);
        let mut regs = Vec::new();
        for v in &b.values {
            let name = ident(&snake(&v.attr.name));
            match v.capacity {
                None => regs.push(reg(
                    v.attr,
                    v.kind.clone(),
                    v.initial,
                    Role::Value,
                    name,
                    self,
                )),
                Some(n) => {
                    regs.push(reg(
                        v.attr,
                        Kind::IntKind {
                            range: Range { min: 0, max: n },
                        },
                        None,
                        Role::Count {
                            list: v.attr.id.clone(),
                        },
                        ident(&format!("{name}_count")),
                        self,
                    ));
                    for position in 0..n {
                        regs.push(reg(
                            v.attr,
                            v.kind.clone(),
                            None,
                            Role::Slot {
                                list: v.attr.id.clone(),
                                position,
                            },
                            ident(&format!("{name}_{position}")),
                            self,
                        ));
                    }
                }
            }
        }
        let state = b.machine.map(|m| {
            (
                ident(&snake(&m.name)),
                format!("{prefix}_{}_t", snake(&m.name)),
            )
        });
        ClassGen {
            b,
            event_type: format!("{prefix}_event_t"),
            prefix,
            regs,
            state,
        }
    }

    fn enum_type(&self, id: &str) -> String {
        let e = self.model.enums.iter().find(|e| e.id == id);
        format!("{}_t", snake(e.map_or(id, |e| e.name.as_str())))
    }

    fn enum_literal(&self, id: &str) -> Option<String> {
        let e = self
            .model
            .enums
            .iter()
            .find(|e| e.literals.iter().any(|l| l.id == id))?;
        let l = e.literals.iter().find(|l| l.id == id)?;
        Some(format!("{}_{}", upper(&e.name), upper(&l.name)))
    }

    fn status_type(&self) -> String {
        format!("{}_status_t", self.prefix)
    }

    /// The status literal of an outcome, named in
    /// `model/targets/systemverilog.tuml`.
    fn status(&self, o: Outcome) -> String {
        self.status_named(&targets::status(targets::systemverilog(), o).name)
    }

    fn status_named(&self, name: &str) -> String {
        format!("{}_{name}", self.prefix.to_ascii_uppercase())
    }

    /// A name from the package, qualified: modules do not import it (some
    /// synthesis tools do not support imports).
    fn q(&self, name: String) -> String {
        format!("{}_pkg::{name}", self.prefix)
    }

    fn qs(&self, o: Outcome) -> String {
        self.q(self.status(o))
    }

    fn qsl(&self, c: &ClassGen<'_>, id: &str) -> String {
        self.q(c.state_literal(id))
    }

    fn qel(&self, c: &ClassGen<'_>, e: Option<&Event<'_>>) -> String {
        self.q(c.event_literal(e))
    }

    /// Every name is generated once: package items, modules, and the ports
    /// and signals of each module.
    fn check_unique(&self) -> Result<(), CartridgeError> {
        let mut seen = BTreeSet::new();
        let add = |seen: &mut BTreeSet<String>, name: String, element: &str| {
            if seen.insert(name.clone()) {
                Ok(())
            } else {
                Err(unsupported(
                    element,
                    format!(
                        "the generated SystemVerilog name `{name}` is used twice; rename an element"
                    ),
                ))
            }
        };
        add(&mut seen, format!("{}_pkg", self.prefix), &self.model.name)?;
        add(&mut seen, self.status_type(), &self.model.name)?;
        for st in &targets::systemverilog().statuses {
            add(&mut seen, self.status_named(&st.name), &self.model.name)?;
        }
        for e in &self.model.enums {
            add(&mut seen, self.enum_type(&e.id), &e.id)?;
            for l in &e.literals {
                add(
                    &mut seen,
                    self.enum_literal(&l.id).unwrap_or_default(),
                    &l.id,
                )?;
            }
        }
        for c in &self.classes {
            let id = &c.b.class.id;
            add(&mut seen, c.prefix.clone(), id)?;
            if let Some(m) = c.b.machine {
                add(&mut seen, c.state.as_ref().unwrap().1.clone(), &m.id)?;
                for st in &m.states {
                    add(&mut seen, c.state_literal(&st.id), &st.id)?;
                }
                add(&mut seen, c.event_type.clone(), &m.id)?;
                add(&mut seen, c.event_literal(None), &m.id)?;
                for e in &c.b.events {
                    add(&mut seen, c.event_literal(Some(e)), &e.transitions[0].id)?;
                }
            }
            // Names inside the module.
            let mut local = BTreeSet::new();
            for r in &c.regs {
                add(&mut local, r.name.clone(), &r.attr.id)?;
                add(&mut local, format!("{}_d", r.name), &r.attr.id)?;
            }
            if let Some((name, _)) = &c.state {
                add(&mut local, name.clone(), id)?;
                add(&mut local, format!("{name}_d"), id)?;
            }
            for e in &c.b.events {
                for p in e.params {
                    add(&mut local, c.param_port(e, p), &e.transitions[0].id)?;
                }
            }
            for q in self.class_queries(c) {
                add(&mut local, query_name(q), &q.query.id)?;
                add(
                    &mut local,
                    format!("{}_out_of_range", query_name(q)),
                    &q.query.id,
                )?;
                for p in &q.query.params {
                    add(&mut local, query_port(q, &p.name), &q.query.id)?;
                }
            }
        }
        Ok(())
    }

    /// The comment that opens every file, its lines without `//`, then
    /// `more` after an empty line.
    fn banner(&self, more: Option<&str>) -> String {
        let mut s = format!(
            "@generated by qed cartridge `verilog` from the model `{}`, version {}.\nDo not edit: change the model, then run `qed gen hardware --model ...`.",
            self.model.name, self.model.version
        );
        if let Some(more) = more {
            s.push_str("\n\n");
            s.push_str(&comment_text(more));
        }
        s
    }

    /// The files the transformation `model/transformations/verilog.tuml`
    /// makes: the package, then the module of each class.
    fn made(&self) -> Result<Design, CartridgeError> {
        static TRANSFORMATION: std::sync::LazyLock<qed_model::transformation::Transformation> =
            std::sync::LazyLock::new(|| {
                qed_model::tuml::transformation::parse(include_str!(
                    "../../../../model/transformations/verilog.tuml"
                ))
                .unwrap_or_else(|e| panic!("model/transformations/verilog.tuml: {e}"))
            });
        use qed_model::metamodels;
        let fail = |e: String| CartridgeError::Transformation(format!("verilog: {e}"));
        let json = |v: serde_json::Result<serde_json::Value>| v.map_err(|e| fail(e.to_string()));
        let target = targets::systemverilog();
        let out = qed_transform::run(
            &TRANSFORMATION,
            &[
                metamodels::bounded(),
                metamodels::procedure(),
                metamodels::qed(),
                metamodels::target(),
            ],
            metamodels::system_verilog(),
            &[
                json(serde_json::to_value(bounded::view(self.model, target)?))?,
                json(serde_json::to_value(&self.procedures))?,
                json(serde_json::to_value(self.model))?,
                json(serde_json::to_value(target))?,
            ],
        )
        .map_err(fail)?;
        serde_json::from_value(out).map_err(|e| fail(e.to_string()))
    }

    /// The package: the statuses, the enumerations of the model, and the
    /// states and events of each class, printed by the grammar. Kept as
    /// the oracle of [`Gen::made`] ([`hand_written`]).
    fn package(&self) -> Result<String, CartridgeError> {
        let statuses = &targets::systemverilog().statuses;
        let mut types = vec![enum_declaration(
            Some("The result of the last event.".into()),
            statuses
                .iter()
                .map(|st| (self.status_named(&st.name), Some(st.description.clone())))
                .collect(),
            self.status_type(),
        )];
        for e in &self.model.enums {
            types.push(enum_declaration(
                Some(comment_text(&format!(
                    "{}\nModel element `{}`.",
                    e.description.as_deref().unwrap_or(&e.name),
                    e.id
                ))),
                e.literals
                    .iter()
                    .map(|l| (self.enum_literal(&l.id).unwrap_or_default(), None))
                    .collect(),
                self.enum_type(&e.id),
            ));
        }
        for c in &self.classes {
            let Some(m) = c.b.machine else { continue };
            types.push(enum_declaration(
                Some(comment_text(&format!(
                    "{}\nModel element `{}`.",
                    m.description
                        .clone()
                        .unwrap_or_else(|| format!("The states of {} {}.", m.name, c.b.class.name)),
                    m.id
                ))),
                m.states
                    .iter()
                    .map(|st| (c.state_literal(&st.id), None))
                    .collect(),
                c.state.as_ref().unwrap().1.clone(),
            ));
            let mut events = vec![(c.event_literal(None), None)];
            events.extend(c.b.events.iter().map(|e| (c.event_literal(Some(e)), None)));
            types.push(enum_declaration(
                Some(format!(
                    "The events of {}: at most one per clock cycle.",
                    c.b.class.name
                )),
                events,
                c.event_type.clone(),
            ));
        }
        print_unit(&Unit::Package {
            banner: self.banner(self.model.description.as_deref()),
            name: format!("{}_pkg", self.prefix),
            types,
        })
    }

    /// An expression in 32-bit signed arithmetic, as SystemVerilog's
    /// metamodel has it (every parenthesis a node), its type, and whether
    /// it is a single operand. `suffix` selects the registers (``) or the
    /// next values (`_d`).
    fn sexpr(
        &self,
        c: &ClassGen<'_>,
        e: Option<&Event<'_>>,
        element: &str,
        x: &Value,
        suffix: &str,
    ) -> Result<(Sv, Ty, bool), CartridgeError> {
        let operand = |r: (Sv, Ty, bool)| if r.2 { r.0 } else { paren(r.0) };
        Ok(match x {
            Value::Constant { value } => {
                let (t, atomic) = lit32(*value);
                (atom(t), Ty::Int, atomic)
            }
            Value::Truth { value } => (atom(if *value { "1'b1" } else { "1'b0" }), Ty::Bool, true),
            Value::Literal { literal } => {
                let l = self
                    .enum_literal(literal)
                    .map(|l| self.q(l))
                    .ok_or_else(|| unsupported(element, format!("unknown value {literal}")))?;
                let owner = literal.rsplit_once('.').map_or("", |p| p.0).to_string();
                (atom(l), Ty::Enum(owner), true)
            }
            Value::Field { attribute: attr } => {
                read_reg_tree(c.reg(&Role::Value, attr, element)?, suffix)
            }
            // Lists are unrolled (`model/targets/systemverilog.tuml`): a
            // count register and one register per position.
            Value::Count { list } => read_reg_tree(
                c.reg(&Role::Count { list: list.clone() }, list, element)?,
                suffix,
            ),
            Value::Element { list, position } => read_reg_tree(
                c.reg(
                    &Role::Slot {
                        list: list.clone(),
                        position: *position,
                    },
                    list,
                    element,
                )?,
                suffix,
            ),
            Value::Choice {
                condition,
                chosen,
                other,
            } => {
                let k = self.sexpr(c, e, element, condition, suffix)?;
                let a = self.sexpr(c, e, element, chosen, suffix)?;
                let b = self.sexpr(c, e, element, other, suffix)?;
                if k.1 != Ty::Bool || a.1 != b.1 {
                    return Err(unsupported(element, "a choice between values of two types"));
                }
                let t = a.1.clone();
                (
                    paren(Sv::Conditional {
                        condition: Box::new(operand(k)),
                        chosen: Box::new(operand(a)),
                        other: Box::new(operand(b)),
                    }),
                    t,
                    true,
                )
            }
            // In a postcondition, printed on the next values (`_d`): the
            // value before the event is the register.
            Value::Earlier { attribute } => self.sexpr(
                c,
                e,
                element,
                &Value::Field {
                    attribute: attribute.clone(),
                },
                "",
            )?,
            Value::Name { name } if self.names.borrow().iter().any(|(n, _, _)| n == name) => {
                let names = self.names.borrow();
                let (_, port, t) = names.iter().find(|(n, _, _)| n == name).unwrap();
                (atom(port.clone()), t.clone(), true)
            }
            Value::Name { name } => {
                let e = e.ok_or_else(|| unsupported(element, "a parameter outside an event"))?;
                let (i, p) = e
                    .params
                    .iter()
                    .enumerate()
                    .find(|(_, p)| p.name == *name)
                    .ok_or_else(|| unsupported(element, format!("unknown parameter {name}")))?;
                (atom(c.param_port(e, p)), ty(&e.kinds[i]), true)
            }
            Value::Unary {
                operator: op,
                operand: inner,
            } => {
                let r = self.sexpr(c, e, element, inner, suffix)?;
                let t = r.1.clone();
                match op {
                    Operator::Not => (unary(UnaryOperator::Not, operand(r)), Ty::Bool, false),
                    Operator::Neg => (unary(UnaryOperator::Negate, operand(r)), t, false),
                    _ => return Err(unsupported(element, format!("{op:?} on one value"))),
                }
            }
            Value::Binary {
                operator: op,
                left: lhs,
                right: rhs,
            } => {
                let l = self.sexpr(c, e, element, lhs, suffix)?;
                let r = self.sexpr(c, e, element, rhs, suffix)?;
                use BinaryOperator as B;
                let (sym, t) = match op {
                    Operator::Add => (B::Add, Ty::Int),
                    Operator::Sub => (B::Sub, Ty::Int),
                    Operator::Mul => (B::Mul, Ty::Int),
                    Operator::Eq => (B::Equal, Ty::Bool),
                    Operator::Ne => (B::NotEqual, Ty::Bool),
                    Operator::Lt => (B::Less, Ty::Bool),
                    Operator::Le => (B::LessOrEqual, Ty::Bool),
                    Operator::Gt => (B::Greater, Ty::Bool),
                    Operator::Ge => (B::GreaterOrEqual, Ty::Bool),
                    Operator::And => (B::And, Ty::Bool),
                    Operator::Or => (B::Or, Ty::Bool),
                    Operator::Not | Operator::Neg => {
                        return Err(unsupported(element, format!("{op:?} on two values")));
                    }
                };
                (binary(sym, operand(l), operand(r)), t, false)
            }
            // `bounded::recursion` refuses operations that call themselves
            // before anything is lowered.
            Value::Accumulate { .. } => {
                return Err(unsupported(
                    element,
                    "a sum over a list is not unrolled for hardware yet",
                ));
            }
            Value::Repeat { .. } => {
                return Err(unsupported(
                    element,
                    "a value computed in rounds, which hardware targets refuse",
                ));
            }
            Value::Apply { operation, .. } => {
                return Err(unsupported(
                    element,
                    format!("{operation} calls itself, which hardware targets refuse"),
                ));
            }
            Value::Total { .. }
            | Value::Pick { .. }
            | Value::Item { .. }
            | Value::Exists { .. }
            | Value::ForAll { .. }
            | Value::Loop { .. } => {
                return Err(unsupported(
                    element,
                    "a list read without being unrolled (`model/targets/systemverilog.tuml` unrolls lists)",
                ));
            }
            Value::Length { .. } | Value::Contains { .. } => {
                return Err(unsupported(
                    element,
                    "text is not supported on hardware targets yet",
                ));
            }
            Value::Fraction { .. } | Value::Text { .. } => {
                return Err(unsupported(
                    element,
                    "decimals and text are not supported on hardware targets",
                ));
            }
        })
    }

    /// The range checks of the registers (``) or next values (`_d`), without
    /// the bounds the register width already guarantees.
    fn range_checks(&self, c: &ClassGen<'_>, suffix: &str) -> Vec<(Sv, String, String)> {
        let mut out = Vec::new();
        for r in &c.regs {
            let Kind::IntKind { range } = &r.kind else {
                continue;
            };
            let read = read_reg_tree(r, suffix).0;
            let mut checks = Vec::new();
            if range.min > r.lo {
                checks.push(paren(binary(
                    BinaryOperator::GreaterOrEqual,
                    read.clone(),
                    atom(lit32(range.min).0),
                )));
            }
            if range.max < r.hi {
                checks.push(paren(binary(
                    BinaryOperator::LessOrEqual,
                    read,
                    atom(lit32(range.max).0),
                )));
            }
            let Some(checks) = all(checks) else {
                continue;
            };
            let (check, note) = match &r.role {
                Role::Value => (checks, r.attr.id.clone()),
                Role::Count { .. } => (checks, format!("the number of {}", r.attr.id)),
                // A position beyond the count holds nothing.
                Role::Slot { list, position } => {
                    let count = c
                        .regs
                        .iter()
                        .find(|x| x.role == Role::Count { list: list.clone() })
                        .expect("a list has a count");
                    (
                        paren(binary(
                            BinaryOperator::Or,
                            paren(binary(
                                BinaryOperator::LessOrEqual,
                                read_reg_tree(count, suffix).0,
                                atom(lit32(*position).0),
                            )),
                            paren(checks),
                        )),
                        format!("each value of {}", r.attr.id),
                    )
                }
            };
            out.push((
                check,
                r.name.clone(),
                format!(
                    "{note}: from {} to {}",
                    words_num(range.min),
                    words_num(range.max)
                ),
            ));
        }
        out
    }

    fn rule_checks(
        &self,
        c: &ClassGen<'_>,
        suffix: &str,
    ) -> Result<Vec<(Sv, String)>, CartridgeError> {
        let mut out = Vec::new();
        for inv in self
            .procedures
            .rules
            .iter()
            .filter(|r| r.class == c.b.class.id)
        {
            let (text, t, _) = self.sexpr(c, None, &inv.rule, &inv.value, suffix)?;
            if t != Ty::Bool {
                return Err(unsupported(&inv.rule, "a rule is a true/false condition"));
            }
            out.push((text, format!("{}: rule \"{}\"", inv.rule, words(&inv.name))));
        }
        Ok(out)
    }
}

/// `typedef enum logic [N:0] { … } ty;`: its values, each with its note,
/// after its comment.
fn enum_declaration(
    comment: Option<String>,
    values: Vec<(String, Option<String>)>,
    name: String,
) -> EnumDeclaration {
    let n = values.len();
    EnumDeclaration {
        comment,
        base: format!("logic [{}:0]", enum_bits(n) - 1),
        values: values
            .into_iter()
            .enumerate()
            .map(|(i, (name, note))| EnumValue {
                name,
                separated: i + 1 < n,
                note,
            })
            .collect(),
        name,
    }
}
