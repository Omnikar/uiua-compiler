use tamago::{
    AssignOp, BaseType, BinOp, Block, Expr, ForBuilder, Statement, Type, UnaryOp, VariableBuilder,
};

pub fn size_t() -> Type {
    Type::base(BaseType::Size)
}

pub fn call(func_name: impl ToString, args: impl Into<Vec<Expr>>) -> Expr {
    Expr::new_fn_call_with_name(func_name.to_string(), args.into())
}

pub fn call_stmt(func_name: impl ToString, args: impl Into<Vec<Expr>>) -> Statement {
    Statement::Expr(call(func_name, args))
}

pub fn dot(expr: Expr, field: impl ToString) -> Expr {
    Expr::new_mem_access(expr, field.to_string())
}

pub fn arrow(expr: Expr, field: impl ToString) -> Expr {
    Expr::new_ptr_mem_access(expr, field.to_string())
}

pub fn ident(name: impl ToString) -> Expr {
    Expr::new_ident(name.to_string())
}

pub fn assign(lhs: Expr, rhs: Expr) -> Statement {
    Statement::Expr(Expr::new_assign(lhs, AssignOp::Assign, rhs))
}

pub fn add(lhs: Expr, rhs: Expr) -> Expr {
    Expr::new_binary(lhs, BinOp::Add, rhs)
}

pub fn sub(lhs: Expr, rhs: Expr) -> Expr {
    Expr::new_binary(lhs, BinOp::Sub, rhs)
}

pub fn mul(lhs: Expr, rhs: Expr) -> Expr {
    Expr::new_binary(lhs, BinOp::Mul, rhs)
}

pub fn eq(lhs: Expr, rhs: Expr) -> Expr {
    Expr::new_binary(lhs, BinOp::Eq, rhs)
}

pub fn lt(lhs: Expr, rhs: Expr) -> Expr {
    Expr::new_binary(lhs, BinOp::LT, rhs)
}

pub fn gt(lhs: Expr, rhs: Expr) -> Expr {
    Expr::new_binary(lhs, BinOp::GT, rhs)
}

pub fn var(var_name: impl ToString, typ: Type, value: Option<Expr>, block: &mut Block) -> Expr {
    let var_name = var_name.to_string();
    let mut var = VariableBuilder::new(var_name.clone(), typ);
    if let Some(value) = value {
        var = var.value(value);
    }
    block.stmts.push(Statement::Variable(var.build()));
    Expr::new_ident(var_name)
}

pub fn elem_count(arr: Expr, rank: usize, block: &mut Block) -> Expr {
    let expr = call("elem_count", [dot(arr, "dims"), Expr::UInt(rank as u64)]);
    var("len", size_t(), Some(expr), block)
}

pub fn malloc(size: Expr) -> Expr {
    call("malloc", [size])
}

pub fn memcpy(dest: Expr, src: Expr, n: Expr, block: &mut Block) {
    block.stmts.push(call_stmt("memcpy", [dest, src, n]));
}

pub fn counting_for(bound: Expr, body: impl FnOnce(Expr) -> Statement) -> Statement {
    let i_expr = ident("i");
    let body = match body(i_expr.clone()) {
        Statement::Block(block) => block,
        stmt => Block::new().statement(stmt).build(),
    };
    Statement::For(
        ForBuilder::new()
            .init_decl(
                VariableBuilder::new_with_str("i", size_t())
                    .value(Expr::UInt(0))
                    .build(),
            )
            .cond(lt(i_expr.clone(), bound))
            .step(Expr::new_unary(i_expr, UnaryOp::Inc))
            .body(body)
            .build(),
    )
}
