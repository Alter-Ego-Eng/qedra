//! C's syntax as its metamodel (`model/self/c.tuml`) has it: the builders
//! the cartridge uses, and the printing grammar `model/grammar/c.print.ebnf`
//! that writes them (step 54d).

use std::sync::LazyLock;

pub(super) use qed_model::c::{
    Annotation, AssignmentOperator, BinaryOperator, EnumMember, Expression as C, File, Function,
    Member, Statement, TopLevel, UnaryOperator,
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
    contract: Vec<String>,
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
    annotation: Vec<String>,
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
