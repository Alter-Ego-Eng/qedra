//! C's syntax as its metamodel (`model/self/c.tuml`) has it: the builders
//! the cartridge uses, and the printing grammar `model/grammar/c.print.ebnf`
//! that writes them (step 54d).

use std::sync::LazyLock;

pub(super) use qed_model::c::{
    Annotation, AssignmentOperator, BinaryOperator, Clause, ClauseKind, EnumMember,
    Expression as C, File, Function, Member, Statement, TopLevel, UnaryOperator,
};
use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;

use super::{CTy, CartridgeError};

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "c.print",
        include_str!("../../../../model/grammar/c.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/c.print.ebnf: {e}"))
});

/// An expression as C text.
pub(super) fn print_c(x: &C) -> Result<String, CartridgeError> {
    let value = serde_json::to_value(x)
        .map_err(|e| CartridgeError::Transformation(format!("c-embedded: {e}")))?;
    qed_model::grammar::unparse::print(&GRAMMAR, "expression", &value)
        .map_err(|e| CartridgeError::Transformation(format!("c-embedded: {e}")))
}

pub(super) fn atom(text: impl Into<String>) -> C {
    C::Atom { text: text.into() }
}

pub(super) fn paren(x: C) -> C {
    C::Paren { inner: Box::new(x) }
}

/// `(int32_t)x`: a stored value read for a calculation.
pub(super) fn int32(x: C) -> C {
    C::Cast {
        type_name: "int32_t".into(),
        operand: Box::new(x),
    }
}

pub(super) fn binary(operator: BinaryOperator, left: C, right: C) -> C {
    C::Binary {
        operator,
        left: Box::new(left),
        right: Box::new(right),
    }
}

pub(super) fn call(function: String, arguments: Vec<C>) -> C {
    C::Call {
        function,
        arguments,
    }
}

/// A number as C writes it (`-5`).
pub(super) fn num(v: i64) -> C {
    atom(v.to_string())
}

pub(super) fn le(a: C, b: C) -> C {
    binary(BinaryOperator::LessOrEqual, a, b)
}

pub(super) fn lt(a: C, b: C) -> C {
    binary(BinaryOperator::Less, a, b)
}

pub(super) fn eq(a: C, b: C) -> C {
    binary(BinaryOperator::Equal, a, b)
}

pub(super) fn ne(a: C, b: C) -> C {
    binary(BinaryOperator::NotEqual, a, b)
}

pub(super) fn both(a: C, b: C) -> C {
    binary(BinaryOperator::And, a, b)
}

pub(super) fn either(a: C, b: C) -> C {
    binary(BinaryOperator::Or, a, b)
}

pub(super) fn implies(a: C, b: C) -> C {
    binary(BinaryOperator::Implies, a, b)
}

pub(super) fn iff(a: C, b: C) -> C {
    binary(BinaryOperator::Equivalent, a, b)
}

pub(super) fn times(a: C, b: C) -> C {
    binary(BinaryOperator::Mul, a, b)
}

pub(super) fn minus(a: C, b: C) -> C {
    binary(BinaryOperator::Sub, a, b)
}

pub(super) fn plus(a: C, b: C) -> C {
    binary(BinaryOperator::Add, a, b)
}

/// `lo <= x <= hi`: ACSL chains comparisons.
pub(super) fn between(lo: C, x: C, hi: C) -> C {
    le(le(lo, x), hi)
}

/// `\forall integer i; body`.
pub(super) fn forall(body: C) -> C {
    C::Forall {
        binder: "integer i".into(),
        body: Box::new(body),
    }
}

/// `low .. high`.
pub(super) fn range(low: C, high: C) -> C {
    C::Range {
        low: Box::new(low),
        high: Box::new(high),
    }
}

/// An ACSL built-in applied (`\valid_read(self)`).
pub(super) fn builtin(name: &str, arguments: Vec<C>) -> C {
    call(name.into(), arguments)
}

pub(super) fn requires(term: C) -> Clause {
    clause(ClauseKind::Requires, vec![term])
}

pub(super) fn ensures(term: C) -> Clause {
    clause(ClauseKind::Ensures, vec![term])
}

pub(super) fn assigns(terms: Vec<C>) -> Clause {
    clause(ClauseKind::Assigns, terms)
}

pub(super) fn invariant(term: C) -> Clause {
    clause(ClauseKind::LoopInvariant, vec![term])
}

pub(super) fn loop_assigns(terms: Vec<C>) -> Clause {
    clause(ClauseKind::LoopAssigns, terms)
}

pub(super) fn variant(term: C) -> Clause {
    clause(ClauseKind::LoopVariant, vec![term])
}

pub(super) fn clause(kind: ClauseKind, terms: Vec<C>) -> Clause {
    Clause { kind, terms }
}

/// `requires \valid_read(self)`.
pub(super) fn readable_self() -> Clause {
    requires(builtin("\\valid_read", vec![atom("self")]))
}

/// `assigns \nothing`.
pub(super) fn assigns_nothing() -> Clause {
    assigns(vec![atom("\\nothing")])
}

/// `0 <= position <= n` and `n - position`, the invariant and the
/// variant of a loop over at most `n` positions.
pub(super) fn position_bounds(counter: &str, n: i64) -> (Clause, Clause) {
    (
        invariant(between(num(0), atom(counter), num(n))),
        variant(minus(num(n), atom(counter))),
    )
}

/// `self->c <= n && \forall integer i; 0 <= i < self->c ==> min <=
/// self->a[i] <= max`: the list holds at most `n` values, each in range.
pub(super) fn all_within(count: &str, n: i64, array: &str, min: i64, max: i64) -> C {
    let c = || atom(format!("self->{count}"));
    both(
        le(c(), num(n)),
        forall(implies(
            lt(le(num(0), atom("i")), c()),
            between(num(min), atom(format!("self->{array}[i]")), num(max)),
        )),
    )
}

/// A file as text.
pub(super) fn print_file(f: &File) -> Result<String, CartridgeError> {
    let value = serde_json::to_value(f)
        .map_err(|e| CartridgeError::Transformation(format!("c-embedded: {e}")))?;
    qed_model::grammar::unparse::print(&GRAMMAR, "file", &value)
        .map_err(|e| CartridgeError::Transformation(format!("c-embedded: {e}")))
}

/// A function on its own, without notes.
pub(super) fn definition(function: Function) -> TopLevel {
    TopLevel::Definition {
        notes: Vec::new(),
        function,
    }
}

/// A function as text, an empty line before it.
pub(super) fn print_function(f: &Function) -> Result<String, CartridgeError> {
    let value = serde_json::to_value(f)
        .map_err(|e| CartridgeError::Transformation(format!("c-embedded: {e}")))?;
    let text = qed_model::grammar::unparse::print(&GRAMMAR, "function", &value)
        .map_err(|e| CartridgeError::Transformation(format!("c-embedded: {e}")))?;
    Ok(format!("\n{text}"))
}

/// A static helper, `{NAME}` until [`Gen::helper`] names it.
pub(super) fn helper_function(
    comment: String,
    contract: Vec<Clause>,
    return_type: &str,
    parameters: Vec<String>,
    body: Vec<Statement>,
) -> Function {
    Function {
        documentation: None,
        comment: Some(comment),
        contract: Some(Annotation { clauses: contract }),
        r#static: true,
        return_type: return_type.into(),
        name: "{NAME}".into(),
        parameters,
        body,
    }
}

pub(super) fn declare(constant: bool, type_name: &str, name: &str, initial: C) -> Statement {
    Statement::Declaration {
        constant,
        type_name: type_name.into(),
        name: name.into(),
        initial: Some(initial),
    }
}

/// `pump_t next;`.
pub(super) fn declare_only(type_name: &str, name: &str) -> Statement {
    Statement::Declaration {
        constant: false,
        type_name: type_name.into(),
        name: name.into(),
        initial: None,
    }
}

/// `if (c) { … }`, then its alternatives (`else if`, `else`).
pub(super) fn if_then(
    condition: C,
    body: Vec<Statement>,
    alternatives: Vec<Statement>,
) -> Statement {
    Statement::IfStatement {
        condition,
        body,
        alternatives,
    }
}

pub(super) fn else_if(condition: C, body: Vec<Statement>) -> Statement {
    Statement::ElseIf { condition, body }
}

pub(super) fn otherwise(body: Vec<Statement>) -> Statement {
    Statement::Else { body }
}

pub(super) fn comment_line(text: impl Into<String>) -> Statement {
    Statement::CommentStatement { text: text.into() }
}

pub(super) fn expression(x: C) -> Statement {
    Statement::ExpressionStatement { expression: x }
}

/// `status = STATUS_OK;`.
pub(super) fn set(target: impl Into<String>, value: C) -> Statement {
    Statement::Assignment {
        target: target.into(),
        operator: AssignmentOperator::Set,
        value,
    }
}

/// `a || b || c`, left to right.
pub(super) fn any_of(terms: Vec<C>) -> Option<C> {
    terms
        .into_iter()
        .reduce(|a, b| binary(BinaryOperator::Or, a, b))
}

pub(super) fn not(x: C) -> C {
    C::Unary {
        operator: UnaryOperator::Not,
        operand: Box::new(x),
    }
}

pub(super) fn assign(target: &str, operator: AssignmentOperator, value: C) -> Statement {
    Statement::Assignment {
        target: target.into(),
        operator,
        value,
    }
}

pub(super) fn ret(name: &str) -> Statement {
    Statement::ReturnStatement { value: atom(name) }
}

pub(super) fn increment(counter: &str) -> C {
    C::Increment {
        operand: Box::new(atom(counter)),
    }
}

/// `(int32_t)self->levels[position]`.
pub(super) fn element_at(array: &str) -> C {
    int32(C::Index {
        array: Box::new(atom(format!("self->{array}"))),
        position: Box::new(atom("position")),
    })
}

/// `(position < self->levels_count) && (position < 8U)`: inside the count
/// and the capacity.
pub(super) fn within(count: &str, capacity: i64) -> C {
    binary(
        BinaryOperator::And,
        paren(binary(
            BinaryOperator::Less,
            atom("position"),
            atom(format!("self->{count}")),
        )),
        paren(binary(
            BinaryOperator::Less,
            atom("position"),
            atom(format!("{capacity}U")),
        )),
    )
}

/// A loop over the positions of a list, after its annotation.
pub(super) fn counted(
    annotation: Vec<Clause>,
    counter_type: &str,
    condition: C,
    body: Vec<Statement>,
) -> Statement {
    Statement::ForStatement {
        annotation: Some(Annotation {
            clauses: annotation,
        }),
        counter_type: counter_type.into(),
        counter: "position".into(),
        start: atom("0U"),
        condition,
        step: increment("position"),
        body,
    }
}

/// A call already written as text (a helper of slice 2 of step 54d).
pub(super) fn text((t, ty, atomic): (String, CTy, bool)) -> (C, CTy, bool) {
    (atom(t), ty, atomic)
}
