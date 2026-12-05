use tamago::{BinOp, BlockBuilder, Expr, Function, FunctionBuilder, ParameterBuilder, Statement, Type};

use super::had::type_suffix;

pub(super) fn make_add(elem_type: &Type) -> Function {
    let name = format!("add_{}", type_suffix(elem_type));
    FunctionBuilder::new_with_str(name.as_str(), elem_type.clone())
        .param(ParameterBuilder::new("a".to_string(), elem_type.clone()).build())
        .param(ParameterBuilder::new("b".to_string(), elem_type.clone()).build())
        .body(
            BlockBuilder::new()
                .statement(Statement::Return(Some(Expr::new_binary(
                    Expr::new_ident_with_str("a"),
                    BinOp::Add,
                    Expr::new_ident_with_str("b"),
                ))))
                .build(),
        )
        .build()
}
