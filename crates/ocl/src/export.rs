//! `qed export --ocl`: rules, ranges, initial values, events and operation
//! contracts as OCL 2.4 constraints (`docs/guide/ocl.md`).
//!
//! Each event is one operation of its class. Parameter ranges become
//! preconditions. Its transitions become one postcondition: an
//! `if … then … else … endif` chain in the machine's order, so the first
//! transition whose state and condition hold decides, as in qed. Every
//! branch states the new state and every attribute's value. Values from
//! before the event are written `@pre`. The final `else` says that nothing
//! changes. Expressions are written fully parenthesised, so OCL's
//! precedence never matters.

use qed_model::ir::{
    BinaryOp, Class, Expr, ListOp, Model, Operation, Parameter, PrimType, Query, StateMachine,
    Transition, TypeRef, UnaryOp,
};
use qed_model::tuml::names::last_segment;

thread_local! {
    /// The classes that are kinds of another class, by id, while a model is
    /// exported: an attribute of one is read through `oclAsType`, as OCL
    /// types navigation statically.
    static KINDS: std::cell::RefCell<std::collections::BTreeSet<String>> =
        const { std::cell::RefCell::new(std::collections::BTreeSet::new()) };
}

/// The OCL text of a model's constraints.
pub fn export(m: &Model) -> Result<String, String> {
    KINDS.with(|k| {
        *k.borrow_mut() = m
            .classes
            .iter()
            .filter(|c| c.superclass.is_some())
            .map(|c| c.id.clone())
            .collect();
    });
    if let Some(t) = m
        .classes
        .iter()
        .filter_map(|c| c.statemachine.as_ref())
        .flat_map(|sm| &sm.transitions)
        .find(|t| t.after.is_some())
    {
        return Err(format!(
            "{}: a timed transition has no OCL form (OCL has no time); export a model without them",
            t.id
        ));
    }
    // OCL has no time type: a moment or a date written as its text would
    // read back as a text, compared with `is less than`.
    let time = |t: &TypeRef| {
        matches!(
            t,
            TypeRef::PrimTypeRef {
                prim: PrimType::Moment | PrimType::Date
            }
        )
    };
    let attrs = m
        .classes
        .iter()
        .flat_map(|c| &c.attrs)
        .filter(|a| time(&a.r#type))
        .map(|a| a.id.clone());
    let queries = m
        .queries
        .iter()
        .filter(|q| q.params.iter().any(|p| time(&p.r#type)))
        .map(|q| q.id.clone());
    let operations = m
        .operations
        .iter()
        .filter(|o| o.params.iter().chain([&o.result]).any(|p| time(&p.r#type)))
        .map(|o| o.id.clone());
    if let Some(id) = attrs.chain(queries).chain(operations).next() {
        return Err(format!(
            "{id}: a moment or a date has no OCL form (OCL has no time); export a model without them"
        ));
    }
    let mut s = format!(
        "-- OCL 2.4 constraints of the qed model {}, version {}.\n\
         -- A strict, two-valued subset of OCL: see docs/guide/ocl.md.\n\
         -- Written by `qed export --ocl`; `qed import --ocl` reads it back.\n\n\
         package {}\n",
        m.name, m.version, m.name
    );
    for c in &m.classes {
        class(&mut s, m, c)?;
    }
    for o in &m.operations {
        operation(&mut s, m, o)?;
    }
    for q in &m.queries {
        query(&mut s, m, q)?;
    }
    s.push_str("\nendpackage\n");
    Ok(s)
}

fn class(s: &mut String, m: &Model, c: &Class) -> Result<(), String> {
    let mut invs = Vec::new();
    for a in &c.attrs {
        let path = format!("self.{}", a.name);
        let list = a.multiplicity.upper != Some(1);
        if let Some(r) = &a.range {
            let bounds = |x: &str| range_bounds(x, r);
            if list {
                let max = a
                    .multiplicity
                    .upper
                    .map(|n| format!("{path}->size() <= {n} and "))
                    .unwrap_or_default();
                invs.push((
                    format!("{}Range", a.name),
                    format!("{max}{path}->forAll(x | {})", bounds("x")),
                ));
            } else {
                invs.push((format!("{}Range", a.name), bounds(&path)));
            }
        } else if list && let Some(n) = a.multiplicity.upper {
            invs.push((format!("{}Range", a.name), format!("{path}->size() <= {n}")));
        }
    }
    // An object that belongs to one of two owners (`A Load belongs to a
    // Floor or a Wall.`): UML's xor between the associations to them.
    let owners = qed_model::owners::ends(m, c);
    if !owners.is_empty() {
        let sizes: Vec<String> = owners
            .iter()
            .map(|e| format!("self.{}->size()", e.name))
            .collect();
        invs.push(("oneOwner".into(), format!("{} = 1", sizes.join(" + "))));
    }
    for inv in &c.invariants {
        // An OCL invariant has no parameters (step 28c).
        if !inv.params.is_empty() {
            return Err(format!(
                "{}: a rule with parameters has no OCL invariant",
                inv.id
            ));
        }
        invs.push((rule_name(&inv.name), expr(&inv.expr, false)?));
    }
    if !invs.is_empty() {
        s.push_str(&format!("\ncontext {}\n", c.name));
        for (name, e) in invs {
            s.push_str(&format!("inv {name}: {e}\n"));
        }
    }
    for d in &c.derived {
        let t = qed_model::expr::type_of(m, &d.value)
            .ok_or_else(|| format!("{}: the derived value has no type", d.id))?;
        s.push_str(&format!(
            "\ncontext {}::{} : {}\nderive: {}\n",
            c.name,
            d.name,
            ty(m, &t, false),
            expr(&d.value, false)?
        ));
    }
    for a in &c.attrs {
        if let Some(i) = &a.initial {
            s.push_str(&format!(
                "\ncontext {}::{} : {}\ninit: {}\n",
                c.name,
                a.name,
                ty(m, &a.r#type, a.multiplicity.upper != Some(1)),
                expr(i, false)?
            ));
        }
    }
    if let Some(sm) = &c.statemachine {
        for (event, ts) in events(sm) {
            event_contract(s, m, c, sm, &event, &ts)?;
        }
    }
    Ok(())
}

/// The transitions of a machine grouped by event, in order of first use.
pub(crate) fn events(sm: &StateMachine) -> Vec<(String, Vec<&Transition>)> {
    let mut out: Vec<(String, Vec<&Transition>)> = Vec::new();
    for t in &sm.transitions {
        match out.iter_mut().find(|(e, _)| *e == t.event.name) {
            Some((_, ts)) => ts.push(t),
            None => out.push((t.event.name.clone(), vec![t])),
        }
    }
    out
}

fn params(m: &Model, ps: &[Parameter]) -> String {
    ps.iter()
        .map(|p| format!("{} : {}", p.name, ty(m, &p.r#type, p.capacity.is_some())))
        .collect::<Vec<_>>()
        .join(", ")
}

fn ranges(s: &mut String, ps: &[Parameter]) {
    for p in ps {
        if let Some(r) = &p.range {
            let x = &p.name;
            let bounds = |x: &str| range_bounds(x, r);
            let text = match p.capacity {
                Some(n) => format!("{x}->size() <= {n} and {x}->forAll(v | {})", bounds("v")),
                None => bounds(x),
            };
            s.push_str(&format!("pre {}Range: {text}\n", p.name));
        }
    }
}

fn event_contract(
    s: &mut String,
    m: &Model,
    c: &Class,
    sm: &StateMachine,
    event: &str,
    ts: &[&Transition],
) -> Result<(), String> {
    let ps = &ts[0].event.params;
    s.push_str(&format!(
        "\ncontext {}::{}({})\n",
        c.name,
        event,
        params(m, ps)
    ));
    ranges(s, ps);
    s.push_str(&format!("post {event}:\n"));
    let state = |id: &str| {
        sm.states
            .iter()
            .find(|st| st.id == id)
            .map_or(last_segment(id).to_string(), |st| st.name.clone())
    };
    for (k, t) in ts.iter().enumerate() {
        let mut cond = format!("self.oclIsInState({})@pre", state(&t.source));
        if let Some(g) = &t.guard {
            cond.push_str(&format!(" and {}", atom(g, true)?));
        }
        s.push_str(&format!(
            "  {}if {cond} then\n",
            if k == 0 { "" } else { "else " }
        ));
        let mut then = vec![format!("self.oclIsInState({})", state(&t.target))];
        for a in &c.attrs {
            let path = format!("self.{}", a.name);
            let value = if let Some(x) = t.effect.iter().find(|x| x.target == a.id) {
                atom(&x.value, true)?
            } else if t.updates.iter().any(|u| u.target == a.id) {
                // One after the other: `clear` forgets what came before it.
                let mut list = format!("{path}@pre");
                for u in t.updates.iter().filter(|u| u.target == a.id) {
                    match (&u.op, &u.value) {
                        (ListOp::Clear, _) => list = "Sequence{}".to_string(),
                        (ListOp::Append, Some(v)) => {
                            list.push_str(&format!("->append({})", expr(v, true)?));
                        }
                        (ListOp::Append, None) => return Err(format!("{}: nothing to add", t.id)),
                    }
                }
                list
            } else if let Some(call) = t.calls.iter().find(|x| x.target == a.id) {
                let args = call
                    .args
                    .iter()
                    .map(|x| expr(x, true))
                    .collect::<Result<Vec<_>, _>>()?;
                format!(
                    "{}::{}({})",
                    m.name,
                    operation_name(m, &call.operation),
                    args.join(", ")
                )
            } else {
                format!("{path}@pre")
            };
            then.push(format!("{path} = {value}"));
        }
        if let Some(post) = &t.afterwards {
            // After the event: attributes as they are now, `@pre` before.
            then.push(atom(post, false)?);
        }
        s.push_str(&format!("    {}\n", then.join(" and ")));
    }
    let mut frame: Vec<String> = sm
        .states
        .iter()
        .map(|st| {
            format!(
                "(self.oclIsInState({n})@pre implies self.oclIsInState({n}))",
                n = st.name
            )
        })
        .collect();
    frame.extend(
        c.attrs
            .iter()
            .map(|a| format!("self.{n} = self.{n}@pre", n = a.name)),
    );
    s.push_str(&format!("  else\n    {}\n", frame.join(" and ")));
    s.push_str(&format!("  {}\n", vec!["endif"; ts.len()].join(" ")));
    Ok(())
}

fn operation_name(m: &Model, id: &str) -> String {
    m.operations
        .iter()
        .find(|o| o.id == id)
        .map_or(last_segment(id).to_string(), |o| o.name.clone())
}

fn operation(out: &mut String, m: &Model, o: &Operation) -> Result<(), String> {
    let head = format!(
        "{}::{}({}) : {}\n",
        m.name,
        o.name,
        params(m, &o.params),
        ty(m, &o.result.r#type, o.result.capacity.is_some())
    );
    let mut s = String::new();
    constraints(&mut s, o)?;
    // A context of OCL has a constraint; an operation without one is said.
    if s.lines().any(|l| !l.starts_with("--")) {
        out.push_str(&format!("\ncontext {head}{s}"));
    } else {
        out.push_str(&format!("\n-- no constraint on {head}{s}"));
    }
    Ok(())
}

/// What an operation takes and gives: its preconditions, its range, its
/// body.
fn constraints(s: &mut String, o: &Operation) -> Result<(), String> {
    ranges(s, &o.params);
    if o.refuses {
        s.push_str(
            "-- or refuses: it may give no result, and the event that calls it is refused\n",
        );
    }
    if let Some(r) = &o.result.range {
        s.push_str(&format!(
            "post resultRange: {}\n",
            range_bounds("result", r)
        ));
    }
    if !o.cases.is_empty() {
        if o.cases.iter().any(|c| c.result.is_none()) {
            s.push_str("-- its cases refuse in some conditions: they are not exported\n");
        } else {
            let mut body = String::new();
            let mut ends = 0;
            for case in &o.cases {
                let v = expr(case.result.as_ref().expect("checked"), false)?;
                match &case.condition {
                    Some(cond) => {
                        body.push_str(&format!("if {} then {v} else ", expr(cond, false)?));
                        ends += 1;
                    }
                    None => body.push_str(&v),
                }
            }
            body.push_str(&" endif".repeat(ends));
            s.push_str(&format!("post body: result = {body}\n"));
        }
    }
    Ok(())
}

/// A query as a side-effect-free operation with a `body`: a finder selects
/// from `allInstances()`, its condition reading each object through the
/// iterator; a query for a class selects from one of its lists or, when it
/// follows an association, from the closure of that end.
fn query(s: &mut String, m: &Model, q: &Query) -> Result<(), String> {
    let (owner, source, var, element) = match (&q.selects, &q.context, &q.list, &q.element) {
        // `each Part reachable through the components`: OCL's `closure`,
        // the objects reached in one or more steps, each once.
        (Some(c), Some(_), _, _) if q.follows.is_some() => {
            let end = last_segment(q.follows.as_deref().unwrap_or_default());
            let mut v = last_segment(c).to_string();
            v[..1].make_ascii_lowercase();
            (
                last_segment(c).to_string(),
                format!("self.{end}->closure({v} | {v}.{end})"),
                v,
                last_segment(c).to_string(),
            )
        }
        (Some(c), _, _, _) => {
            let mut v = last_segment(c).to_string();
            v[..1].make_ascii_lowercase();
            (
                m.name.clone(),
                format!("{}.allInstances()", last_segment(c)),
                v,
                last_segment(c).to_string(),
            )
        }
        (None, Some(c), Some(l), Some(v)) => {
            let attr = m
                .classes
                .iter()
                .flat_map(|k| k.attrs.iter())
                .find(|a| &a.id == l)
                .ok_or_else(|| format!("{}: no list {l}", q.id))?;
            (
                last_segment(c).to_string(),
                format!("self.{}", last_segment(l)),
                v.clone(),
                ty(m, &attr.r#type, false),
            )
        }
        _ => return Err(format!("{}: a query selects a class or a list", q.id)),
    };
    let mut body = source;
    if let Some(c) = &q.condition {
        // A finder's condition reads the selected object, not `self`.
        let mut text = expr(c, false)?;
        if q.selects.is_some() {
            text = text.replace("self.", &format!("{var}."));
        }
        body.push_str(&format!("->select({var} | {text})"));
    }
    // `ordered by the KEY` (step 27), before any projection, so the key is
    // still there to read; `sortedBy` keeps the order of equal keys, as qed
    // does, and `asOrderedSet` after it keeps the sorted order.
    // Highest first sorts by the negated key, so equal keys keep their
    // order; the elements of a list are values, and equal ones are the same.
    if let Some(o) = &q.ordering {
        let key = match &o.key {
            Some(k) => {
                let attr = m
                    .classes
                    .iter()
                    .flat_map(|c| c.attrs.iter())
                    .find(|a| &a.id == k)
                    .ok_or_else(|| format!("{}: no attribute {k}", q.id))?;
                let key = match &o.end {
                    Some(end) => format!("{var}.{}.{}", last_segment(end), last_segment(k)),
                    None => format!("{var}.{}", last_segment(k)),
                };
                match (o.descending, &attr.r#type) {
                    (false, _) => key,
                    (
                        true,
                        TypeRef::PrimTypeRef {
                            prim: PrimType::String,
                        },
                    ) => {
                        return Err(format!(
                            "{}: OCL has no order of texts from the highest, and reversing a sort reverses equal keys",
                            q.id
                        ));
                    }
                    (true, _) => format!("-{key}"),
                }
            }
            None => var.clone(),
        };
        body.push_str(&format!("->sortedBy({var} | {key})"));
        if o.descending && o.key.is_none() {
            body.push_str("->reverse()");
        }
    }
    let mut result = element;
    if let Some(p) = &q.projection {
        body.push_str(&format!("->collect({var} | {var}.{})", last_segment(p)));
        let attr = m
            .classes
            .iter()
            .flat_map(|k| k.attrs.iter())
            .find(|a| &a.id == p)
            .ok_or_else(|| format!("{}: no attribute {p}", q.id))?;
        result = ty(m, &attr.r#type, false);
    }
    let kind = if q.distinct {
        body.push_str("->asOrderedSet()");
        "OrderedSet"
    } else {
        if q.follows.is_some() {
            // The closure is a set; qed answers in a sequence (by id).
            body.push_str("->asSequence()");
        }
        "Sequence"
    };
    // The object beside each answer is read from it (`use.run`).
    if let Some(end) = &q.joined {
        s.push_str(&format!(
            "\n-- each given with the {} it leads to",
            last_segment(end)
        ));
    }
    // OCL gives every answer: the pages are said, not expressed.
    if let Some(n) = q.page {
        s.push_str(&format!(
            "\n-- given in pages of at most {n}: this is their whole"
        ));
    }
    s.push_str(&format!(
        "\ncontext {owner}::{}({}) : {kind}({result})\n",
        q.name,
        params(m, &q.params)
    ));
    ranges(s, &q.params);
    s.push_str(&format!("post body: result = {body}\n"));
    Ok(())
}

/// The OCL name of a rule: the IR's (`neverMoreThanProgrammed`).
pub(crate) fn rule_name(name: &str) -> String {
    name.to_string()
}

/// `x >= 0 and x <= 1200`: a range's bounds as numbers (a decimal's with
/// its decimals), an excluded one compared with `>` or `<`; a range with
/// one bound compares with it alone (`x >= 0`).
fn range_bounds(x: &str, r: &qed_model::ir::Range) -> String {
    let lo = if r.min_excluded { ">" } else { ">=" };
    let hi = if r.max_excluded { "<" } else { "<=" };
    let low = format!("{x} {lo} {}", r.number(r.min, None));
    let high = format!("{x} {hi} {}", r.number(r.max, None));
    match (r.has_min(), r.has_max()) {
        (true, false) => low,
        (false, true) => high,
        _ => format!("{low} and {high}"),
    }
}

fn ty(m: &Model, t: &TypeRef, list: bool) -> String {
    let one = match t {
        TypeRef::PrimTypeRef { prim } => match prim {
            PrimType::Bool => "Boolean".to_string(),
            PrimType::Int => "Integer".to_string(),
            PrimType::Decimal => "Real".to_string(),
            PrimType::String | PrimType::Id => "String".to_string(),
            // Refused by `export` before: OCL has no time.
            PrimType::Moment | PrimType::Date => "String".to_string(),
        },
        TypeRef::EnumTypeRef { target } | TypeRef::ClassTypeRef { target } => m
            .enums
            .iter()
            .find(|e| &e.id == target)
            .map_or(last_segment(target).to_string(), |e| e.name.clone()),
    };
    if list {
        format!("Sequence({one})")
    } else {
        one
    }
}

/// An expression, without outer parentheses.
pub(crate) fn expr(e: &Expr, pre: bool) -> Result<String, String> {
    let s = atom(e, pre)?;
    Ok(match e {
        Expr::Binary { .. } => s[1..s.len() - 1].to_string(),
        _ => s,
    })
}

/// An expression that can stand as an operand: binary operations in
/// parentheses. With `pre`, attributes are read before the event.
fn atom(e: &Expr, pre: bool) -> Result<String, String> {
    let at = if pre { "@pre" } else { "" };
    Ok(match e {
        Expr::BoolLit { value } => value.to_string(),
        Expr::IntLit { value } => value.to_string(),
        Expr::DecimalLit { value } => value.clone(),
        Expr::StringLit { value } => {
            format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
        }
        Expr::EnumLit { literal } => {
            let (e, l) = literal
                .rsplit_once('.')
                .ok_or_else(|| format!("{literal}: not an enumeration value"))?;
            format!("{}::{l}", last_segment(e))
        }
        Expr::AttrRef { attr } => format!("self.{}{at}", last_segment(attr)),
        Expr::ParamRef { name } => name.clone(),
        Expr::TextTest { .. } => {
            return Err(
                "a test of a text's letters has no OCL form in qed's subset (OCL has no character classes)"
                    .to_string(),
            );
        }
        // A library operation of the model, called by its name (its
        // `context` is the model).
        Expr::Invoke { operation, args } => format!(
            "{}({})",
            last_segment(operation),
            args.iter()
                .map(|a| expr(a, pre))
                .collect::<Result<Vec<_>, _>>()?
                .join(", ")
        ),
        Expr::Reachable { edges, .. } => {
            return Err(format!(
                "reachability through {edges} has no OCL form in qed's subset (OCL's ->closure builds a collection)"
            ));
        }
        Expr::Accumulate { .. } => {
            return Err(
                "a sum over a list has no OCL form in qed's subset yet (OCL writes it with ->collect(…)->sum())"
                    .to_string(),
            );
        }
        Expr::Concat { .. } | Expr::Slice { .. } | Expr::Lowercase { .. } | Expr::Spell { .. } => {
            return Err(
                "texts made from texts (followed by, characters, lowercase, concatenation) have no OCL form in qed's subset yet (OCL's substring refuses positions outside the text)"
                    .to_string(),
            );
        }
        Expr::Parts { .. } => {
            return Err(
                "the parts of an object have no OCL form in qed's subset (OCL has no generic containment walk)"
                    .to_string(),
            );
        }
        Expr::Repeat { .. } => {
            return Err(
                "a value computed in rounds has no OCL form in qed's subset yet (OCL writes it with ->iterate)"
                    .to_string(),
            );
        }
        Expr::Presence { value, present } => format!(
            "{}->{}()",
            atom(value, pre)?,
            if *present { "notEmpty" } else { "isEmpty" }
        ),
        // An attribute that a kind declares (`the heights of the
        // elevation`, read where a kind test holds): the object as that
        // kind first.
        Expr::Member { object, attr } => match attr.rsplit_once('.') {
            Some((owner, name)) if KINDS.with(|k| k.borrow().contains(owner)) => format!(
                "{}.oclAsType({}).{name}",
                atom(object, pre)?,
                last_segment(owner)
            ),
            _ => format!("{}.{}", atom(object, pre)?, last_segment(attr)),
        },
        // `the elevation is a ListedElevation`.
        Expr::KindTest { value, kind } => {
            format!("{}.oclIsKindOf({})", atom(value, pre)?, last_segment(kind))
        }
        Expr::Before { attr } => format!("self.{}@pre", last_segment(attr)),
        Expr::DerivedRef { derived } => format!("self.{}{at}", last_segment(derived)),
        Expr::Unary { op, operand } => match op {
            UnaryOp::Not => format!("(not {})", atom(operand, pre)?),
            UnaryOp::Neg => format!("-{}", atom(operand, pre)?),
        },
        // OCL has no power operator: a whole power is written as products
        // (`qed_model::formulas`), another one is refused.
        Expr::Binary {
            op: BinaryOp::Pow, ..
        } => match qed_model::formulas::expand_expr(e) {
            Expr::Binary {
                op: BinaryOp::Pow, ..
            } => {
                return Err(
                    "a power whose exponent is not a whole number up to 16 has no OCL operator"
                        .into(),
                );
            }
            expanded => atom(&expanded, pre)?,
        },
        // A formula (step 57) is its body; OCL's Real has `abs`, `min`,
        // `max` and `floor`.
        Expr::Formula { body } => atom(body, pre)?,
        Expr::Apply {
            function,
            argument,
            others,
        } => {
            use qed_model::ir::Function as F;
            let args: Vec<&Expr> = std::iter::once(argument.as_ref()).chain(others).collect();
            let arg = |i: usize| -> Result<String, String> {
                atom(args.get(i).ok_or("a function without its argument")?, pre)
            };
            match function {
                F::Abs => format!("{}.abs()", arg(0)?),
                F::Floor => format!("{}.floor()", arg(0)?),
                F::Ceiling => format!("-(-{}).floor()", arg(0)?),
                F::Min | F::Max => {
                    let name = if *function == F::Min { "min" } else { "max" };
                    let mut s = arg(0)?;
                    for i in 1..args.len() {
                        s = format!("{s}.{name}({})", arg(i)?);
                    }
                    s
                }
                F::Sqrt | F::Exp | F::Ln | F::Sin | F::Cos | F::Tan => {
                    return Err(format!("{function:?} is not an OCL operation"));
                }
            }
        }
        Expr::Binary { op, lhs, rhs } => {
            let o = match op {
                BinaryOp::Div => "/",
                BinaryOp::Pow => unreachable!("written above"),
                BinaryOp::Add => "+",
                BinaryOp::Sub => "-",
                BinaryOp::Mul => "*",
                BinaryOp::Eq => "=",
                BinaryOp::Ne => "<>",
                BinaryOp::Lt | BinaryOp::Earlier => "<",
                BinaryOp::Le => "<=",
                BinaryOp::Gt | BinaryOp::Later => ">",
                BinaryOp::Ge => ">=",
                BinaryOp::And => "and",
                BinaryOp::Or => "or",
            };
            format!("({} {o} {})", atom(lhs, pre)?, atom(rhs, pre)?)
        }
        Expr::Count { list } => format!("self.{}{at}->size()", last_segment(list)),
        Expr::Sum { list } => format!("self.{}{at}->sum()", last_segment(list)),
        // The objects of an end of an association (step 28d).
        Expr::LinkedCount { end } => format!("self.{}{at}->size()", last_segment(end)),
        Expr::LinkedEach {
            all,
            var,
            end,
            body,
        } => format!(
            "self.{}{at}->{}({var} | {})",
            last_segment(end),
            if *all { "forAll" } else { "exists" },
            expr(body, pre)?
        ),
        Expr::LinkedSum { var, end, value } => format!(
            "self.{}{at}->collect({var} | {})->sum()",
            last_segment(end),
            expr(value, pre)?
        ),
        // OCL's max() and min() are undefined on an empty collection; qed's
        // value then (`empty`) comes back from the list's range on import.
        Expr::Extreme { list, extremum, .. } => format!(
            "self.{}{at}->{}()",
            last_segment(list),
            match extremum {
                qed_model::ir::Extremum::Largest => "max",
                qed_model::ir::Extremum::Smallest => "min",
            }
        ),
        // OCL's first() and last() are invalid on an empty sequence; the gate
        // accepts qed's only where the list is shown not to be empty.
        Expr::EndOf { list, which } => format!(
            "self.{}{at}->{}()",
            last_segment(list),
            match which {
                qed_model::ir::ListEnd::First => "first",
                qed_model::ir::ListEnd::Last => "last",
            }
        ),
        Expr::Length { text } => format!("{}.size()", atom(text, pre)?),
        Expr::Contains { text, part } => {
            format!("({}.indexOf({}) > 0)", atom(text, pre)?, expr(part, pre)?)
        }
        Expr::Choice {
            condition,
            chosen,
            other,
        } => format!(
            "(if {} then {} else {} endif)",
            expr(condition, pre)?,
            expr(chosen, pre)?,
            expr(other, pre)?
        ),
        Expr::Exists { var, list, body } => format!(
            "self.{}{at}->exists({var} | {})",
            last_segment(list),
            expr(body, pre)?
        ),
        Expr::ForAll { var, list, body } => format!(
            "self.{}{at}->forAll({var} | {})",
            last_segment(list),
            expr(body, pre)?
        ),
        Expr::Distinct {
            var,
            other,
            list,
            filter,
            same,
        } => {
            let l = format!("self.{}{at}", last_segment(list));
            let f = |v: &str| -> Result<String, String> {
                Ok(
                    if matches!(filter.as_ref(), Expr::BoolLit { value: true }) {
                        "true".to_string()
                    } else {
                        expr(&qed_model::expr::rename_param(filter, var, v), pre)?
                    },
                )
            };
            // Two different elements that both meet the filter are not the
            // same: OCL compares the elements, not their places, so a list
            // with the same object twice fails as in qed.
            format!(
                "{l}->forAll({var}, {other} | ({var} <> {other} and {} and {}) implies not ({}))",
                f(var)?,
                f(other)?,
                expr(same, pre)?
            )
        }
        // `the ids of the enums followed by the ids of the literals of the
        // enums are distinct`: navigating through a collection is OCL's
        // shorthand `collect`, sequences are joined by `union`, and
        // `isUnique` says no value occurs twice.
        // OCL has no power of integers: doubling as many times as the
        // exponent says (an empty range, below 1, leaves 1).
        // The far end of an association: OCL navigates by the end's name.
        Expr::Linked { end } => format!("self.{}{at}", last_segment(end)),
        Expr::LinkedFrom { object, end } => {
            format!("{}.{}", atom(object, pre)?, last_segment(end))
        }
        // A conversion is exact: a multiplication by its factor.
        Expr::Convert { value, factor, .. } => format!("({} * {factor})", atom(value, pre)?),
        Expr::PowerOfTwo { exponent } => format!(
            "Sequence{{1..{}}}->iterate(i; p : Integer = 1 | p * 2)",
            atom(exponent, pre)?
        ),
        Expr::AllDistinct { parts } => {
            let mut joined = Vec::new();
            for p in parts {
                let (first, rest) = p
                    .path
                    .split_first()
                    .ok_or_else(|| "a part of `are distinct` walks no list".to_string())?;
                let mut t = format!("self.{}{at}", last_segment(first));
                for a in rest.iter().chain(p.key.iter()) {
                    t.push('.');
                    t.push_str(last_segment(a));
                }
                joined.push(t);
            }
            let mut out = joined[0].clone();
            for j in &joined[1..] {
                out = format!("{out}->union({j})");
            }
            format!("{out}->isUnique(v | v)")
        }
        // The positions of the list but the last, each with the next one.
        Expr::Consecutive {
            var,
            next,
            list,
            body,
        } => {
            let l = format!("self.{}{at}", last_segment(list));
            format!(
                "Sequence{{1..{l}->size() - 1}}->forAll(i | let {var} = {l}->at(i), {next} = {l}->at(i + 1) in {})",
                expr(body, pre)?
            )
        }
        Expr::EachWord { .. } => {
            return Err(
                "the words of a text have no OCL form in qed's subset (OCL has no standard way to split a text)"
                    .to_string(),
            );
        }
        Expr::OneOf {
            value,
            object,
            parts,
        } => {
            let o = atom(object, pre)?;
            let mut joined = Vec::new();
            for p in parts {
                let (first, rest) = p
                    .path
                    .split_first()
                    .ok_or_else(|| "a part of `is one of` walks no list".to_string())?;
                let mut t = format!("{o}.{}", last_segment(first));
                for a in rest.iter().chain(p.key.iter()) {
                    t.push('.');
                    t.push_str(last_segment(a));
                }
                joined.push(t);
            }
            let mut out = joined[0].clone();
            for j in &joined[1..] {
                out = format!("{out}->union({j})");
            }
            format!("{out}->includes({})", expr(value, pre)?)
        }
        Expr::ElementsOf {
            all,
            var,
            object,
            list,
            body,
        } => format!(
            "{}.{}->{}({var} | {})",
            match list.rsplit_once('.') {
                // A list that a kind declares: the object as that kind.
                Some((owner, _)) if KINDS.with(|k| k.borrow().contains(owner)) => {
                    format!("{}.oclAsType({})", atom(object, pre)?, last_segment(owner))
                }
                _ => atom(object, pre)?,
            },
            last_segment(list),
            if *all { "forAll" } else { "exists" },
            expr(body, pre)?
        ),
    })
}
