use tamago::{
    AssignOp, BaseType, BinOp, Block, Expr, ForBuilder, Function, FunctionBuilder,
    ParameterBuilder, Statement, Type, UnaryOp, VariableBuilder,
};

use super::had::had_name;

pub(super) fn make_transpose(elem_type: &Type, rank: usize) -> Function {
    let had = Type::base(BaseType::TypeDef(had_name(elem_type, rank)));
    let idws = |s: &str| Expr::new_ident_with_str(s);

    // out.<field>[i] = a.<field>[(i + 1) % rank]
    let roll = |field: &str| {
        Statement::Expr(Expr::new_assign(
            (|v: &str, f: &str, index: Expr| {
                Expr::new_arr_index(Expr::new_mem_access_with_str(idws(v), f), index)
            })("out", field, idws("i")),
            AssignOp::Assign,
            (|v: &str, f: &str, index: Expr| {
                Expr::new_arr_index(Expr::new_mem_access_with_str(idws(v), f), index)
            })(
                "a",
                field,
                Expr::new_binary(
                    Expr::new_binary(idws("i"), BinOp::Add, Expr::Int(1)),
                    BinOp::Mod,
                    Expr::UInt(rank as _),
                ),
            ),
        ))
    };

    // for (size_t i = 0; i < rank; ++i)
    let loop_ = ForBuilder::new()
        .init_decl(
            VariableBuilder::new_with_str("i", Type::base(BaseType::Size))
                .value(Expr::UInt(0))
                .build(),
        )
        .cond(Expr::new_binary(
            idws("i"),
            BinOp::LT,
            Expr::UInt(rank as _),
        ))
        .step(Expr::new_unary(idws("i"), UnaryOp::PreInc))
        .body(
            Block::new()
                .statement(roll("dims"))
                .statement(roll("strides"))
                .build(),
        )
        .build();

    FunctionBuilder::new_with_str(
        &format!("transpose_{}", had_name(elem_type, rank)),
        had.clone(),
    )
    .param(ParameterBuilder::new_with_str("a", had.clone()).build())
    .body(
        Block::new()
            .statement(Statement::Variable(
                // copy the original HAD and then run the loop on it
                // so we get two strided views of the same array
                VariableBuilder::new_with_str("out", had)
                    .value(idws("a"))
                    .build(),
            ))
            .statement(Statement::For(loop_))
            .statement(Statement::Return(Some(idws("out"))))
            .build(),
    )
    .build()
}
