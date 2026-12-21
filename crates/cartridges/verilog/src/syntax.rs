//! SystemVerilog's syntax as its metamodel (`model/self/system-verilog.tuml`)
//! has it: the builders the cartridge uses, and the printing grammar
//! `model/grammar/system-verilog.print.ebnf` that writes them (step 54d).

use std::sync::LazyLock;

use qed_model::grammar::printing::parse_ebnf;
use qed_model::grammars::PrintingGrammar;
pub(super) use qed_model::systemverilog::{BinaryOperator, Expression as Sv, UnaryOperator};

use super::CartridgeError;

static GRAMMAR: LazyLock<PrintingGrammar> = LazyLock::new(|| {
    parse_ebnf(
        "system-verilog.print",
        include_str!("../../../../model/grammar/system-verilog.print.ebnf"),
    )
    .unwrap_or_else(|e| panic!("model/grammar/system-verilog.print.ebnf: {e}"))
});

/// An expression as SystemVerilog text.
pub(super) fn print_sv(x: &Sv) -> Result<String, CartridgeError> {
    let value = serde_json::to_value(x)
        .map_err(|e| CartridgeError::Transformation(format!("verilog: {e}")))?;
    qed_model::grammar::unparse::print(&GRAMMAR, "expression", &value)
        .map_err(|e| CartridgeError::Transformation(format!("verilog: {e}")))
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
