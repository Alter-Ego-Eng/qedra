//! SystemVerilog's syntax as its metamodel (`model/self/system-verilog.tuml`)
//! has it: the builders the cartridge uses, and the printing grammar
//! `model/grammar/system-verilog.print.ebnf` that writes the package and the
//! modules (step 54d).

use std::sync::LazyLock;

use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;
pub(super) use qed_model::systemverilog::{
    AssignmentKind, BinaryOperator, CheckKind, EnumDeclaration, EnumValue, Expression as Sv, Port,
    Statement, UnaryOperator, Unit,
};

use super::CartridgeError;

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "system-verilog.print",
        include_str!("../../../../model/grammar/system-verilog.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/system-verilog.print.ebnf: {e}"))
});

fn print<T: serde::Serialize>(rule: &str, x: &T) -> Result<String, CartridgeError> {
    let value = serde_json::to_value(x)
        .map_err(|e| CartridgeError::Transformation(format!("verilog: {e}")))?;
    print_value(rule, &value)
}

fn print_value(rule: &str, value: &serde_json::Value) -> Result<String, CartridgeError> {
    qed_model::grammar::unparse::print(&GRAMMAR, rule, value)
        .map_err(|e| CartridgeError::Transformation(format!("verilog: {e}")))
}

/// A package or a module the transformation made, as the text of its file.
pub(super) fn print_made(unit: &serde_json::Value) -> Result<String, CartridgeError> {
    print_value("unit", unit)
}

/// A package or a module as the text of its file.
pub(super) fn print_unit(x: &Unit) -> Result<String, CartridgeError> {
    print("unit", x)
}

/// An expression as SystemVerilog text.
#[cfg(test)]
pub(super) fn print_sv(x: &Sv) -> Result<String, CartridgeError> {
    print("expression", x)
}

pub(super) fn atom(text: impl Into<String>) -> Sv {
    Sv::Atom { text: text.into() }
}

pub(super) fn paren(x: Sv) -> Sv {
    Sv::Paren { inner: Box::new(x) }
}

/// `32'(x)`.
pub(super) fn sized(width: impl Into<String>, x: Sv) -> Sv {
    Sv::SizeCast {
        width: width.into(),
        operand: Box::new(x),
    }
}

/// `$signed(x)`.
pub(super) fn signed(x: Sv) -> Sv {
    Sv::Call {
        function: "$signed".into(),
        arguments: vec![x],
    }
}

pub(super) fn unary(operator: UnaryOperator, x: Sv) -> Sv {
    Sv::Unary {
        operator,
        operand: Box::new(x),
    }
}

pub(super) fn binary(operator: BinaryOperator, left: Sv, right: Sv) -> Sv {
    Sv::Binary {
        operator,
        left: Box::new(left),
        right: Box::new(right),
    }
}

/// `a && b && …`, left to right; `None` for no terms.
pub(super) fn all(terms: Vec<Sv>) -> Option<Sv> {
    terms
        .into_iter()
        .reduce(|a, b| binary(BinaryOperator::And, a, b))
}

/// `a || b || …`, left to right; `None` for no terms.
pub(super) fn any(terms: Vec<Sv>) -> Option<Sv> {
    terms
        .into_iter()
        .reduce(|a, b| binary(BinaryOperator::Or, a, b))
}

pub(super) fn comment_line(text: impl Into<String>) -> Statement {
    Statement::CommentLine { text: text.into() }
}

/// A compiler directive, at the left margin.
pub(super) fn directive(text: impl Into<String>) -> Statement {
    Statement::Directive { text: text.into() }
}

pub(super) fn declare(type_name: impl Into<String>, name: impl Into<String>) -> Statement {
    Statement::Declaration {
        type_name: type_name.into(),
        name: name.into(),
    }
}

/// `target = value;`.
pub(super) fn set(target: impl Into<String>, value: Sv) -> Statement {
    Statement::Assignment {
        target: target.into(),
        kind: AssignmentKind::Blocking,
        value,
    }
}

/// `target <= value;`.
pub(super) fn next(target: impl Into<String>, value: Sv) -> Statement {
    Statement::Assignment {
        target: target.into(),
        kind: AssignmentKind::NonBlocking,
        value,
    }
}

pub(super) fn check(kind: CheckKind, condition: Sv, note: Option<String>) -> Statement {
    Statement::Check {
        kind,
        condition,
        note,
    }
}

/// `if (condition) statement`, on one line.
pub(super) fn guarded(condition: Sv, statement: Statement) -> Statement {
    Statement::Guarded {
        condition,
        statement: Box::new(statement),
    }
}

/// `if (c) begin … end`, without alternatives.
pub(super) fn when(condition: Sv, body: Vec<Statement>) -> Statement {
    Statement::IfStatement {
        condition,
        body,
        alternatives: Vec::new(),
    }
}

/// `if … else if … else …`: the branches in order, then the last
/// alternative; without branches, the statements of the last alternative.
pub(super) fn chain(
    branches: Vec<(Sv, Vec<Statement>)>,
    last: Option<Vec<Statement>>,
) -> Vec<Statement> {
    let mut branches = branches.into_iter();
    let Some((condition, body)) = branches.next() else {
        return last.unwrap_or_default();
    };
    let mut alternatives: Vec<Statement> = branches
        .map(|(condition, body)| Statement::ElseIf { condition, body })
        .collect();
    alternatives.extend(last.map(|body| Statement::Else { body }));
    vec![Statement::IfStatement {
        condition,
        body,
        alternatives,
    }]
}

/// `always_comb begin … end`.
pub(super) fn always_comb(body: Vec<Statement>) -> Statement {
    Statement::AlwaysComb { body }
}

/// The lines of a comment, each without its `//`, from model text.
pub(super) fn comment_text(text: &str) -> String {
    qed_cartridge_api::doc::lines(text)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expressions_and_statements_print_by_the_grammar() {
        let x = binary(
            BinaryOperator::Add,
            signed(sized("32", atom("count"))),
            atom("32'sd1"),
        );
        assert_eq!(print_sv(&x).unwrap(), "$signed(32'(count)) + 32'sd1");
        let neg = unary(UnaryOperator::Negate, paren(x.clone()));
        assert_eq!(print_sv(&neg).unwrap(), "-($signed(32'(count)) + 32'sd1)");
        // Without branches, a chain is its last alternative.
        let last = vec![comment_line("nothing")];
        assert_eq!(chain(Vec::new(), Some(last.clone())), last);
        let module = Unit::Module {
            banner: "Generated.\n\nA counter.".into(),
            name: "counter".into(),
            ports: vec![Port {
                declaration: "input  logic clk".into(),
                separated: false,
                note: Some("the clock".into()),
            }],
            items: vec![always_comb(vec![
                directive("`ifdef FORMAL"),
                guarded(
                    unary(UnaryOperator::Not, atom("rst")),
                    check(CheckKind::Assert, x, None),
                ),
                directive("`endif"),
            ])],
        };
        assert_eq!(
            print_unit(&module).unwrap(),
            "// Generated.\n//\n// A counter.\nmodule counter (\n    input  logic clk // the clock\n);\n    always_comb begin\n`ifdef FORMAL\n        if (!rst) assert ($signed(32'(count)) + 32'sd1);\n`endif\n    end\n\nendmodule : counter\n"
        );
    }
}
