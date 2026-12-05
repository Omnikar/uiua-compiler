use tamago::{
    AssignOp, BaseType, BinOp, Block, BlockBuilder, Expr, ForBuilder, Function, FunctionBuilder,
    ParameterBuilder, Statement, Type, UnaryOp, VariableBuilder,
};

use super::had::{had_name, type_suffix};

pub(super) fn make_negate(elem_type: &Type) -> Function {
    let name = format!("negate_{}", type_suffix(elem_type));
    FunctionBuilder::new_with_str(name.as_str(), elem_type.clone())
        .param(ParameterBuilder::new("a".to_string(), elem_type.clone()).build())
        .body(
            BlockBuilder::new()
                .statement(Statement::Return(Some(Expr::new_unary(
                    Expr::new_ident_with_str("a"),
                    UnaryOp::Neg,
                ))))
                .build(),
        )
        .build()
}

pub(super) fn make_not(elem_type: &Type) -> Function {
    let name = format!("not_{}", type_suffix(elem_type));
    FunctionBuilder::new_with_str(name.as_str(), elem_type.clone())
        .param(ParameterBuilder::new("a".to_string(), elem_type.clone()).build())
        .body(
            BlockBuilder::new()
                .statement(Statement::Return(Some(Expr::new_binary(
                    Expr::Int(1),
                    BinOp::Sub,
                    Expr::new_ident_with_str("a"),
                ))))
                .build(),
        )
        .build()
}

pub(super) fn make_sign(elem_type: &Type) -> Function {
    let name = format!("sign_{}", type_suffix(elem_type));
    let a = Expr::new_ident_with_str("a");
    let gt_zero = Expr::new_binary(a.clone(), BinOp::GT, Expr::Int(0));
    let lt_zero = Expr::new_binary(a, BinOp::LT, Expr::Int(0));
    FunctionBuilder::new_with_str(name.as_str(), elem_type.clone())
        .param(ParameterBuilder::new("a".to_string(), elem_type.clone()).build())
        .body(
            BlockBuilder::new()
                .statement(Statement::Return(Some(Expr::new_binary(
                    gt_zero,
                    BinOp::Sub,
                    lt_zero,
                ))))
                .build(),
        )
        .build()
}

pub(super) fn make_reciprocal(elem_type: &Type) -> Function {
    let name = format!("recip_{}", type_suffix(elem_type));
    FunctionBuilder::new_with_str(name.as_str(), elem_type.clone())
        .param(ParameterBuilder::new("a".to_string(), elem_type.clone()).build())
        .body(
            BlockBuilder::new()
                .statement(Statement::Return(Some(Expr::new_binary(
                    Expr::Int(1),
                    BinOp::Div,
                    Expr::new_ident_with_str("a"),
                ))))
                .build(),
        )
        .build()
}

pub(super) fn make_monadic_math(op_name: &str, c_fn: &str, elem_type: &Type) -> Function {
    let name = format!("{op_name}_{}", type_suffix(elem_type));
    FunctionBuilder::new_with_str(name.as_str(), elem_type.clone())
        .param(ParameterBuilder::new("a".to_string(), elem_type.clone()).build())
        .body(
            BlockBuilder::new()
                .statement(Statement::Return(Some(Expr::new_fn_call(
                    Expr::new_ident_with_str(c_fn),
                    vec![Expr::new_ident_with_str("a")],
                ))))
                .build(),
        )
        .build()
}

pub(super) fn make_monadic_pervasive(elem_type: &Type, rank: usize, kernel: &Function) -> Function {
    let had = Type::base(BaseType::TypeDef(had_name(elem_type, rank)));
    let idws = |s: &str| Expr::new_ident_with_str(s);

    // idx = a.offset + i0 * a.strides[0] + ... + i_{rank-1} * a.strides[rank-1]
    let mut idx_expr = Expr::new_mem_access_with_str(idws("a"), "offset");
    for d in 0..rank {
        let iter_var = format!("i{d}");
        let stride = Expr::new_arr_index(
            Expr::new_mem_access_with_str(idws("a"), "strides"),
            Expr::UInt(d as _),
        );
        let term = Expr::new_binary(idws(&iter_var), BinOp::Mul, stride);
        idx_expr = Expr::new_binary(idx_expr, BinOp::Add, term);
    }

    let data_elem = Expr::new_arr_index(
        Expr::new_mem_access_with_str(idws("a"), "data"),
        idws("idx"),
    );
    let call_kernel = Expr::new_fn_call(idws(&kernel.name), vec![data_elem.clone()]);
    let assign_elem = Statement::Expr(Expr::new_assign(data_elem, AssignOp::Assign, call_kernel));

    let mut body = Block::new()
        .statement(Statement::Variable(
            VariableBuilder::new_with_str("idx", Type::base(BaseType::Size))
                .value(idx_expr)
                .build(),
        ))
        .statement(assign_elem)
        .build();

    for d in (0..rank).rev() {
        let iter_var = format!("i{d}");
        let dim = Expr::new_arr_index(
            Expr::new_mem_access_with_str(idws("a"), "dims"),
            Expr::UInt(d as _),
        );
        let loop_ = ForBuilder::new()
            .init_decl(
                VariableBuilder::new_with_str(&iter_var, Type::base(BaseType::Size))
                    .value(Expr::UInt(0))
                    .build(),
            )
            .cond(Expr::new_binary(idws(&iter_var), BinOp::LT, dim))
            .step(Expr::new_unary(idws(&iter_var), UnaryOp::PreInc))
            .body(body)
            .build();
        body = Block::new().statement(Statement::For(loop_)).build();
    }

    FunctionBuilder::new_with_str(
        &format!("{}_{}", kernel.name, had_name(elem_type, rank)),
        Type::base(BaseType::Void),
    )
    .param(ParameterBuilder::new_with_str("a", had).build())
    .body(body)
    .build()
}
