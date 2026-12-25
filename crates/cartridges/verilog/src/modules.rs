//! One module per class: registers, formal properties, queries and events,
//! built as SystemVerilog's metamodel has them and printed by the grammar
//! `model/grammar/system-verilog.print.ebnf` (step 54d).

use super::syntax::{
    CheckKind, Port, always_comb, any, chain, check, comment_line, declare, directive, guarded,
    next, set, when,
};
use super::*;

/// `@(posedge clk)`: the clock of every register and property.
const CLOCK: &str = "@(posedge clk)";

fn not(x: Sv) -> Sv {
    unary(UnaryOperator::Not, x)
}

fn and(a: Sv, b: Sv) -> Sv {
    binary(BinaryOperator::And, a, b)
}

fn eq(a: Sv, b: Sv) -> Sv {
    binary(BinaryOperator::Equal, a, b)
}

/// `!rst && accepted && rules_ok`: a transition taken and kept.
fn kept() -> Sv {
    and(and(not(atom("rst")), atom("accepted")), atom("rules_ok"))
}

impl<'a> Gen<'a> {
    /// The module as this builder writes it: the oracle of the banner and the
    /// ports the transformation makes.
    pub(super) fn module(&self, c: &ClassGen<'_>) -> Result<String, CartridgeError> {
        let cls = c.b.class;
        let banner = self.banner(Some(&format!(
            "{}\nModel element `{}`.",
            cls.description
                .clone()
                .unwrap_or_else(|| format!("A {}.", cls.name)),
            cls.id
        )));

        // Ports
        let mut ports: Vec<(String, Option<String>)> = vec![
            ("input  logic clk".into(), None),
            (
                "input  logic rst".into(),
                Some("synchronous, active high: every value to its initial value".into()),
            ),
        ];
        if c.state.is_some() {
            ports.push((
                format!("input  {} ev", self.q(c.event_type.clone())),
                Some("the event of this cycle".into()),
            ));
            for e in &c.b.events {
                for p in e.params {
                    let range = p.range.as_ref().map_or(String::new(), |r| {
                        format!(", from {} to {}", words_num(r.min), words_num(r.max))
                    });
                    ports.push((
                        format!("input  {} {}", self.param_decl(p), c.param_port(e, p)),
                        Some(format!("{} of `{}`{range}", words(&p.name), words(&e.name))),
                    ));
                }
            }
        }
        for q in self.class_queries(c) {
            for p in &q.query.params {
                let range = p.range.as_ref().map_or(String::new(), |r| {
                    format!(", from {} to {}", words_num(r.min), words_num(r.max))
                });
                ports.push((
                    format!("input  {} {}", self.param_decl(p), query_port(q, &p.name)),
                    Some(format!(
                        "{} of the query `{}`{range}",
                        words(&p.name),
                        words(&q.query.name)
                    )),
                ));
            }
        }
        for r in &c.regs {
            let mut note = match &r.role {
                Role::Value => r
                    .attr
                    .description
                    .as_deref()
                    .map(|d| doc::lines(d).next().unwrap_or_default().to_string()),
                Role::Count { .. } => Some(format!("the number of the {}", words(&r.attr.name))),
                Role::Slot { position, .. } => Some(format!(
                    "position {position} of the {}, held when the count is above {position}",
                    words(&r.attr.name)
                )),
            };
            if let Kind::IntKind { range } = &r.kind {
                let text = format!("from {} to {}", words_num(range.min), words_num(range.max));
                note = Some(match note {
                    Some(n) if !n.is_empty() => format!("{n} ({text})"),
                    _ => text,
                });
            }
            ports.push((format!("output {} {}", r.decl, r.name), note));
        }
        if let Some((name, t)) = &c.state {
            ports.push((format!("output {} {name}", self.q(t.clone())), None));
        }
        for q in self.class_queries(c) {
            let n = capacity(c, q.list);
            ports.push((
                format!("output logic [{}:0] {}", n - 1, query_name(q)),
                Some(format!(
                    "query `{}`: bit i is set when position i of the {} is selected",
                    words(&q.query.name),
                    words(
                        c.b.values
                            .iter()
                            .find(|v| v.attr.id == q.list)
                            .map_or(q.list, |v| v.attr.name.as_str())
                    )
                )),
            ));
            if q.query.params.iter().any(|p| p.range.is_some()) {
                ports.push((
                    format!("output logic {}_out_of_range", query_name(q)),
                    Some(
                        "a parameter of the query is outside its range: nothing is selected".into(),
                    ),
                ));
            }
        }
        ports.push((
            format!("output {} status", self.q(self.status_type())),
            Some("the result of the last event".into()),
        ));
        let n = ports.len();
        let ports = ports
            .into_iter()
            .enumerate()
            .map(|(i, (declaration, note))| Port {
                declaration,
                separated: i + 1 < n,
                note,
            })
            .collect();

        print_unit(&Unit::Module {
            banner,
            name: c.prefix.clone(),
            ports,
            items: self.items(c, self.made_items(c)?)?,
        })
    }

    /// The next value of each register, and what the event of the cycle does.
    fn declarations(&self, c: &ClassGen<'_>) -> Vec<Statement> {
        let mut items = vec![
            Statement::BlankLine,
            comment_line("Next values: the result of this cycle's event."),
        ];
        for r in &c.regs {
            items.push(declare(r.decl.clone(), format!("{}_d", r.name)));
        }
        if let Some((name, t)) = &c.state {
            items.push(declare(self.q(t.clone()), format!("{name}_d")));
        }
        items.push(declare(self.q(self.status_type()), "status_d"));
        items.push(declare("logic", "accepted"));
        items.push(declare("logic", "rules_ok"));
        if c.state.is_some() {
            items.push(directive("`ifdef FORMAL"));
            items.push(comment_line(
                "The transition taken in this cycle (0: none), for the covers.",
            ));
            items.push(declare(
                format!("logic [{}:0]", c.transition_bits() - 1),
                "f_transition",
            ));
            items.push(directive("`endif"));
        }

        items
    }

    /// The registers, clocked: their initial values at reset, else the next.
    fn clocked(&self, c: &ClassGen<'_>) -> Result<Vec<Statement>, CartridgeError> {
        let mut reset = Vec::new();
        for r in &c.regs {
            reset.push(next(r.name.clone(), atom(self.initial(c, r)?)));
        }
        if let Some((name, _)) = &c.state {
            let m = c.b.machine.unwrap();
            reset.push(next(name.clone(), atom(self.qsl(c, &m.initial))));
        }
        reset.push(next("status", atom(self.qs(Outcome::Ok))));
        let mut run = Vec::new();
        for r in &c.regs {
            run.push(next(r.name.clone(), atom(format!("{}_d", r.name))));
        }
        if let Some((name, _)) = &c.state {
            run.push(next(name.clone(), atom(format!("{name}_d"))));
        }
        run.push(next("status", atom("status_d")));
        Ok(vec![
            Statement::BlankLine,
            Statement::AlwaysFf {
                trigger: CLOCK.into(),
                body: chain(vec![(atom("rst"), reset)], Some(run)),
            },
        ])
    }

    /// What is inside a module as this builder writes it, without what the
    /// cartridge adds ([`Gen::items`]): the oracle of what the
    /// transformation makes.
    fn made_items(&self, c: &ClassGen<'_>) -> Result<Vec<Statement>, CartridgeError> {
        let mut items = self.declarations(c);
        items.push(Statement::BlankLine);
        items.push(self.next_values(c)?);
        items.extend(self.clocked(c)?);
        items.extend(self.properties(c)?);
        Ok(items)
    }

    /// The next values: the registers, kept if a range or a rule would break.
    fn next_values(&self, c: &ClassGen<'_>) -> Result<Statement, CartridgeError> {
        let mut body = Vec::new();
        for r in &c.regs {
            body.push(set(format!("{}_d", r.name), atom(r.name.clone())));
        }
        if let Some((name, _)) = &c.state {
            body.push(set(format!("{name}_d"), atom(name.clone())));
        }
        body.push(set("status_d", atom("status")));
        body.push(set("accepted", atom("1'b0")));
        if c.state.is_some() {
            body.push(directive("`ifdef FORMAL"));
            body.push(set(
                "f_transition",
                atom(format!("{}'d0", c.transition_bits())),
            ));
            body.push(directive("`endif"));
        }

        // Rules on the result
        body.push(comment_line(
            "The ranges and rules of the model must hold on the result.",
        ));
        body.push(set("rules_ok", atom("1'b1")));
        for (check, _, note) in self.range_checks(c, "_d") {
            body.push(comment_line(note));
            body.push(set("rules_ok", and(atom("rules_ok"), check)));
        }
        for (check, note) in self.rule_checks(c, "_d")? {
            body.push(comment_line(note));
            body.push(set("rules_ok", and(atom("rules_ok"), paren(check))));
        }
        let mut undo = Vec::new();
        for r in &c.regs {
            undo.push(set(format!("{}_d", r.name), atom(r.name.clone())));
        }
        if let Some((name, _)) = &c.state {
            undo.push(set(format!("{name}_d"), atom(name.clone())));
        }
        undo.push(set("status_d", atom(self.qs(Outcome::RuleBroken))));
        body.push(when(and(atom("accepted"), not(atom("rules_ok"))), undo));
        Ok(always_comb(body))
    }

    /// The ranges and rules as properties, for simulation.
    fn properties(&self, c: &ClassGen<'_>) -> Result<Vec<Statement>, CartridgeError> {
        let cls = c.b.class;
        let mut items = Vec::new();
        let ranges = self.range_checks(c, "");
        let rules = self.rule_checks(c, "")?;
        if !ranges.is_empty() || !rules.is_empty() {
            items.push(directive("`else"));
            items.push(directive("`ifndef SYNTHESIS"));
            items.push(comment_line(
                "The ranges and rules hold in every cycle after reset (the gate proves",
            ));
            items.push(comment_line(
                "it for the model; these check the design in simulation).",
            ));
            let property = |label: String, condition: Sv| Statement::PropertyAssertion {
                label,
                clock: CLOCK.into(),
                reset: "disable iff (rst)".into(),
                condition,
            };
            for (check, name, note) in &ranges {
                items.push(comment_line(note.clone()));
                items.push(property(format!("{name}_in_range"), check.clone()));
            }
            for ((check, note), inv) in rules.iter().zip(&cls.invariants) {
                items.push(comment_line(note.clone()));
                items.push(property(
                    format!("rule_{}", snake(&inv.name)),
                    paren(check.clone()),
                ));
            }
            items.push(directive("`endif"));
        }
        items.push(directive("`endif"));
        Ok(items)
    }

    /// What is inside a module: `made`, with the events of the class in its
    /// next values, then its queries, and the formal section after its
    /// registers, which this crate builds until the transformation does.
    pub(super) fn items(
        &self,
        c: &ClassGen<'_>,
        made: Vec<Statement>,
    ) -> Result<Vec<Statement>, CartridgeError> {
        let mut items = Vec::new();
        for mut x in made {
            if let Statement::AlwaysComb { body } = &mut x {
                if c.state.is_some() {
                    let after = body
                        .iter()
                        .position(
                            |b| matches!(b, Statement::Directive { text } if text == "`endif"),
                        )
                        .ok_or_else(|| missing(&c.prefix))?;
                    body.insert(after + 1, self.events(c)?);
                }
                items.push(x);
                items.extend(self.query_logic(c)?);
            } else if matches!(x, Statement::AlwaysFf { .. }) {
                items.push(x);
                let (ranges, rules) = (self.range_checks(c, ""), self.rule_checks(c, "")?);
                items.extend(self.formal(c, &ranges, &rules)?);
            } else {
                items.push(x);
            }
        }
        Ok(items)
    }

    /// The formal section (`ifdef FORMAL`, read by Yosys for
    /// `scripts/check-formal.sh`): from reset, for every input sequence,
    /// the ranges, the rules and the encodings of enumerated registers hold
    /// (proved by k-induction), and every transition can happen and is kept.
    /// The casts that narrow a value to its register are checked where they
    /// are made, in the events.
    pub(super) fn formal(
        &self,
        c: &ClassGen<'_>,
        ranges: &[(Sv, String, String)],
        rules: &[(Sv, String)],
    ) -> Result<Vec<Statement>, CartridgeError> {
        let mut s = vec![
            Statement::BlankLine,
            directive("`ifdef FORMAL"),
            comment_line("Formal verification (scripts/check-formal.sh): every run starts in"),
            comment_line("reset, then any input may come in any cycle."),
            Statement::InitialStatement {
                body: Box::new(check(CheckKind::Assume, atom("rst"), None)),
            },
        ];
        let le = |a: String, b: String| binary(BinaryOperator::LessOrEqual, atom(a), atom(b));
        // Enumerated inputs hold one of their values (their ports are typed).
        let mut body = Vec::new();
        for e in &c.b.events {
            for p in e.params {
                if let qed_model::ir::TypeRef::EnumTypeRef { target } = &p.r#type
                    && let Some(last) = self.last_literal(target)
                {
                    body.push(check(CheckKind::Assume, le(c.param_port(e, p), last), None));
                }
            }
        }
        let mut valid = Vec::new();
        for r in &c.regs {
            if let Kind::EnumKind { enumeration } = &r.kind
                && let Some(last) = self.last_literal(enumeration)
            {
                valid.push((le(r.name.clone(), last), r.attr.id.clone()));
            }
        }
        if let (Some((name, _)), Some(m)) = (&c.state, c.b.machine)
            && !m.states.len().is_power_of_two()
        {
            let last = m.states.last().expect("a state machine has states");
            valid.push((le(name.clone(), self.qsl(c, &last.id)), m.id.clone()));
        }
        let statuses = &targets::systemverilog().statuses;
        if !statuses.len().is_power_of_two() {
            let last = statuses.last().expect("the target has statuses");
            valid.push((
                le("status".into(), self.q(self.status_named(&last.name))),
                "the status".to_string(),
            ));
        }
        let mut asserts = Vec::new();
        for (x, _, note) in ranges {
            asserts.push(check(CheckKind::Assert, x.clone(), Some(note.clone())));
        }
        for (x, note) in rules {
            asserts.push(check(CheckKind::Assert, x.clone(), Some(note.clone())));
        }
        for (x, note) in valid {
            asserts.push(check(
                CheckKind::Assert,
                x,
                Some(format!("{note}: a declared value")),
            ));
        }
        body.push(when(not(atom("rst")), asserts));
        s.push(always_comb(body));
        if c.state.is_some() {
            let bits = c.transition_bits();
            let taken = |k: usize| eq(atom("f_transition"), atom(format!("{bits}'d{k}")));
            s.push(comment_line(
                "Every transition can happen, and is kept (no rule undoes it).",
            ));
            let mut covers = Vec::new();
            let mut k = 0;
            for e in &c.b.events {
                for t in &e.transitions {
                    k += 1;
                    covers.push(check(CheckKind::Cover, taken(k), Some(t.id.clone())));
                }
            }
            s.push(always_comb(vec![when(kept(), covers)]));
            // Postconditions: when a transition is taken, the next values
            // (`_d`) and the registers (the values before the event) meet
            // its `afterwards …`. The gate proved it of the model.
            let mut posts = Vec::new();
            let mut k = 0;
            let procedures = self
                .procedures
                .machines
                .iter()
                .find(|m| m.class == c.b.class.id)
                .map_or(&[][..], |m| &m.procedures[..]);
            for (e, p) in c.b.events.iter().zip(procedures) {
                for b in &p.branches {
                    k += 1;
                    if let Some(post) = &b.afterwards {
                        let (x, _, _) = self.sexpr(c, Some(e), &b.transition, post, "_d")?;
                        posts.push(guarded(
                            taken(k),
                            check(
                                CheckKind::Assert,
                                x,
                                Some(format!("{}: afterwards", b.transition)),
                            ),
                        ));
                    }
                }
            }
            if !posts.is_empty() {
                s.push(comment_line(
                    "Postconditions of transitions, on the values they leave.",
                ));
                s.push(always_comb(vec![when(kept(), posts)]));
            }
        }
        Ok(s)
    }

    /// The last value of an enumeration, qualified, when the type's width
    /// also holds undeclared values.
    pub(super) fn last_literal(&self, enumeration: &str) -> Option<String> {
        let e = self.model.enums.iter().find(|e| e.id == enumeration)?;
        if e.literals.len().is_power_of_two() {
            return None;
        }
        let last = e.literals.last()?;
        Some(self.q(self.enum_literal(&last.id)?))
    }
    pub(super) fn initial(&self, c: &ClassGen<'_>, r: &Reg<'_>) -> Result<String, CartridgeError> {
        let id = &r.attr.id;
        let _ = c;
        // A list starts empty; its positions hold nothing until added.
        if r.role != Role::Value {
            return Ok(match &r.kind {
                Kind::IntKind { .. } => lit_w(0, r.width, r.signed),
                Kind::BoolKind => "1'b0".to_string(),
                Kind::EnumKind { enumeration } => self
                    .model
                    .enums
                    .iter()
                    .find(|e| e.id == *enumeration)
                    .and_then(|e| e.literals.first())
                    .and_then(|l| self.enum_literal(&l.id))
                    .map(|l| self.q(l))
                    .ok_or_else(|| unsupported(id, "an enumeration without values"))?,
            });
        }
        let Some(initial) = r.initial else {
            return Err(unsupported(&r.attr.id, "a value without an initial value"));
        };
        Ok(match (initial, &r.kind) {
            (Expr::IntLit { value }, Kind::IntKind { .. }) => lit_w(*value, r.width, r.signed),
            (Expr::BoolLit { value }, Kind::BoolKind) => {
                if *value { "1'b1" } else { "1'b0" }.to_string()
            }
            (Expr::EnumLit { literal }, Kind::EnumKind { .. }) => self
                .enum_literal(literal)
                .map(|l| self.q(l))
                .ok_or_else(|| unsupported(id, "the initial value is not a known literal"))?,
            _ => return Err(unsupported(id, "the initial value does not match the type")),
        })
    }
    /// The declaration of a parameter's input port.
    pub(super) fn param_decl(&self, p: &Parameter) -> String {
        match &p.r#type {
            qed_model::ir::TypeRef::EnumTypeRef { target } => self.q(self.enum_type(target)),
            qed_model::ir::TypeRef::PrimTypeRef {
                prim: qed_model::ir::PrimType::Bool,
            } => "logic".to_string(),
            _ => "logic signed [31:0]".to_string(),
        }
    }
    /// The queries of a class's lists.
    pub(super) fn class_queries<'q>(
        &'q self,
        c: &ClassGen<'_>,
    ) -> impl Iterator<Item = &'q BoundedQuery<'a>> {
        let id = c.b.class.id.clone();
        self.queries.iter().filter(move |q| q.class == id)
    }

    /// Queries, answered from the registers in the same cycle: for each
    /// position of the list, whether it is held and meets the condition
    /// (`model/targets/systemverilog.tuml` unrolls lists).
    pub(super) fn query_logic(&self, c: &ClassGen<'_>) -> Result<Vec<Statement>, CartridgeError> {
        let mut s = Vec::new();
        let caps = rewrite::capacities(self.model);
        for q in self.class_queries(c) {
            let name = query_name(q);
            s.push(Statement::BlankLine);
            s.push(comment_line(format!(
                "Query `{}` ({}).",
                words(&q.query.name),
                q.query.id
            )));
            *self.names.borrow_mut() = q
                .query
                .params
                .iter()
                .zip(&q.kinds)
                .map(|(p, k)| (p.name.clone(), query_port(q, &p.name), ty(k)))
                .collect();
            let mut body = Vec::new();
            let mut checks = Vec::new();
            for p in &q.query.params {
                let Some(r) = &p.range else { continue };
                let port = query_port(q, &p.name);
                if r.min > INT32_MIN {
                    checks.push(paren(binary(
                        BinaryOperator::Less,
                        atom(port.clone()),
                        atom(lit32(r.min).0),
                    )));
                }
                if r.max < INT32_MAX {
                    checks.push(paren(binary(
                        BinaryOperator::Greater,
                        atom(port),
                        atom(lit32(r.max).0),
                    )));
                }
            }
            let guard = any(checks).map(|x| {
                body.push(set(format!("{name}_out_of_range"), x));
                not(atom(format!("{name}_out_of_range")))
            });
            let condition = q.query.condition.as_ref().map(lower);
            let selected = rewrite::selection(
                &caps,
                q.list,
                q.query.element.as_deref().unwrap_or_default(),
                condition.as_ref(),
            );
            for (i, v) in selected.iter().enumerate() {
                let printed = self.sexpr(c, None, &q.query.id, v, "");
                let (x, t, _) = match printed {
                    Ok(x) => x,
                    Err(e) => {
                        self.names.borrow_mut().clear();
                        return Err(e);
                    }
                };
                if t != Ty::Bool {
                    self.names.borrow_mut().clear();
                    return Err(unsupported(&q.query.id, "a condition is true or false"));
                }
                let value = match &guard {
                    Some(g) => and(g.clone(), paren(x)),
                    None => paren(x),
                };
                body.push(set(format!("{name}[{i}]"), value));
            }
            self.names.borrow_mut().clear();
            s.push(always_comb(body));
        }
        Ok(s)
    }

    /// `<register>_d = <value>;`, with, for an integer narrowed to its
    /// register, the formal check that the cast loses nothing (the gate
    /// proved the value fits).
    pub(super) fn assign(
        &self,
        c: &ClassGen<'_>,
        e: &Event<'_>,
        id: &str,
        r: &Reg<'_>,
        v: &Value,
    ) -> Result<Vec<Statement>, CartridgeError> {
        let target = format!("{}_d", r.name);
        if let (Value::Constant { value }, Kind::IntKind { .. }) = (v, &r.kind) {
            return Ok(vec![set(target, atom(lit_w(*value, r.width, r.signed)))]);
        }
        let (x, vt, _) = self.sexpr(c, Some(e), id, v, "")?;
        if vt != ty(&r.kind) {
            return Err(unsupported(
                id,
                "the value does not have the attribute's type",
            ));
        }
        if vt != Ty::Int {
            return Ok(vec![set(target, x)]);
        }
        Ok(vec![
            set(target, sized(r.width.to_string(), x.clone())),
            directive("`ifdef FORMAL"),
            guarded(
                not(atom("rst")),
                check(
                    CheckKind::Assert,
                    eq(read_reg_tree(r, "_d").0, paren(x)),
                    Some(format!("the value fits {}", r.name)),
                ),
            ),
            directive("`endif"),
        ])
    }

    /// The `case` over the events of this cycle.
    pub(super) fn events(&self, c: &ClassGen<'_>) -> Result<Statement, CartridgeError> {
        let m = c.b.machine.unwrap();
        let state = &c.state.as_ref().unwrap().0;
        let mut items = Vec::new();
        let bits = c.transition_bits();
        let mut k = 0;
        let procedures = self
            .procedures
            .machines
            .iter()
            .find(|m| m.class == c.b.class.id)
            .map_or(&[][..], |m| &m.procedures[..]);
        for (e, p) in c.b.events.iter().zip(procedures) {
            let mut branches = Vec::new();
            let mut range_checks = Vec::new();
            for (param, a) in e.params.iter().zip(&p.arguments) {
                let Some(r) = &a.range else { continue };
                let port = c.param_port(e, param);
                if r.min > INT32_MIN {
                    range_checks.push(paren(binary(
                        BinaryOperator::Less,
                        atom(port.clone()),
                        atom(lit32(r.min).0),
                    )));
                }
                if r.max < INT32_MAX {
                    range_checks.push(paren(binary(
                        BinaryOperator::Greater,
                        atom(port),
                        atom(lit32(r.max).0),
                    )));
                }
            }
            if let Some(x) = any(range_checks) {
                branches.push((x, vec![set("status_d", atom(self.qs(Outcome::OutOfRange)))]));
            }
            for b in &p.branches {
                let id = &b.transition;
                if !b.updates.is_empty() {
                    return Err(unsupported(
                        id,
                        "a list changed without being unrolled (`model/targets/systemverilog.tuml` unrolls lists)",
                    ));
                }
                if !b.calls.is_empty() {
                    return Err(unsupported(
                        id,
                        "operations are not supported on hardware targets yet",
                    ));
                }
                let in_source = paren(eq(atom(state.clone()), atom(self.qsl(c, &b.source))));
                let cond = match (&b.condition, b.guarded) {
                    (Some(g), true) => {
                        let (x, gt, _) = self.sexpr(c, Some(e), id, g, "")?;
                        if gt != Ty::Bool {
                            return Err(unsupported(id, "a condition is true or false"));
                        }
                        and(in_source, paren(x))
                    }
                    _ => in_source,
                };
                let mut body = vec![comment_line(id.clone())];
                for a in &b.writes {
                    let r = c.reg(&Role::Value, &a.attribute, id)?;
                    body.extend(self.assign(c, e, id, r, &a.value)?);
                }
                // Lists, unrolled: positions, then the count.
                for st in &b.stores {
                    let role = match st.position {
                        Some(position) => Role::Slot {
                            list: st.list.clone(),
                            position,
                        },
                        None => Role::Count {
                            list: st.list.clone(),
                        },
                    };
                    let r = c.reg(&role, &st.list, id)?;
                    match &st.when {
                        None => body.extend(self.assign(c, e, id, r, &st.value)?),
                        Some(w) => {
                            let (x, wt, _) = self.sexpr(c, Some(e), id, w, "")?;
                            if wt != Ty::Bool {
                                return Err(unsupported(id, "a condition is true or false"));
                            }
                            body.push(when(x, self.assign(c, e, id, r, &st.value)?));
                        }
                    }
                }
                k += 1;
                body.extend([
                    set(format!("{state}_d"), atom(self.qsl(c, &b.target))),
                    set("status_d", atom(self.qs(Outcome::Ok))),
                    set("accepted", atom("1'b1")),
                    directive("`ifdef FORMAL"),
                    set("f_transition", atom(format!("{bits}'d{k}"))),
                    directive("`endif"),
                ]);
                branches.push((cond, body));
            }
            for source in &p.refused {
                branches.push((
                    eq(atom(state.clone()), atom(self.qsl(c, source))),
                    vec![
                        comment_line(format!(
                            "{} in {}: no condition holds",
                            words(&e.name),
                            c.b.state_name(source)
                        )),
                        set("status_d", atom(self.qs(Outcome::Refused))),
                    ],
                ));
            }
            let otherwise = vec![
                comment_line(format!(
                    "{}: {} is not allowed in this state",
                    m.id,
                    words(&e.name)
                )),
                set("status_d", atom(self.qs(Outcome::NotAllowed))),
            ];
            items.push(Statement::CaseItem {
                label: self.qel(c, Some(e)),
                body: chain(branches, Some(otherwise)),
            });
        }
        items.push(Statement::CaseItem {
            label: "default".into(),
            body: vec![comment_line("No event: nothing changes.")],
        });
        Ok(Statement::CaseStatement {
            subject: atom("ev"),
            items,
        })
    }
}
