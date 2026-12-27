use crate::{
    codegen::TypeCache,
    tir::{ValueInfo, types},
};
use tamago::{
    AssignOp, BaseType, BinOp, Block, Expr, ForBuilder, GlobalStatement, Scope, Statement, Type,
    UnaryOp, VariableBuilder,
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

pub fn index(arr: Expr, idx: Expr) -> Expr {
    Expr::new_arr_index(arr, idx)
}

pub fn cast(typ: Type, expr: Expr) -> Expr {
    Expr::new_cast(typ, expr)
}

pub fn addr(expr: Expr) -> Expr {
    Expr::new_unary(expr, UnaryOp::AddrOf)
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

pub fn lte(lhs: Expr, rhs: Expr) -> Expr {
    Expr::new_binary(lhs, BinOp::LTE, rhs)
}

pub fn gte(lhs: Expr, rhs: Expr) -> Expr {
    Expr::new_binary(lhs, BinOp::GTE, rhs)
}

pub fn or(lhs: Expr, rhs: Expr) -> Expr {
    Expr::new_binary(lhs, BinOp::Or, rhs)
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

pub fn sizeof(typ: Type) -> Expr {
    Expr::new_sizeof(typ)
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

pub fn counting_for_with_init(
    init: Expr,
    bound: Expr,
    body: impl FnOnce(Expr) -> Statement,
) -> Statement {
    let i_expr = ident("i");
    let body = match body(i_expr.clone()) {
        Statement::Block(block) => block,
        stmt => Block::new().statement(stmt).build(),
    };
    Statement::For(
        ForBuilder::new()
            .init_decl(
                VariableBuilder::new_with_str("i", size_t())
                    .value(init)
                    .build(),
            )
            .cond(lt(i_expr.clone(), bound))
            .step(Expr::new_unary(i_expr, UnaryOp::Inc))
            .body(body)
            .build(),
    )
}

pub fn counting_for(bound: Expr, body: impl FnOnce(Expr) -> Statement) -> Statement {
    counting_for_with_init(Expr::Int(0), bound, body)
}

pub fn make_const(ty: Type) -> Type {
    use tamago::TypeQualifier;
    match ty {
        Type::Base { base, mut quals } => {
            quals.push(TypeQualifier::Const);
            Type::Base { base, quals }
        }
        Type::Pointer { mut quals, to } => {
            quals.push(TypeQualifier::Const);
            Type::Pointer { quals, to }
        }
        Type::Array { size, of } => Type::Array {
            size,
            of: Box::new(make_const(*of)),
        },
        Type::Raw(s) => Type::Raw(format!("const {s}")),
        t @ Type::Function { .. } => t,
    }
}

pub fn constant(value: &ValueInfo, type_cache: &mut TypeCache, scope: &mut Scope) -> Expr {
    let typ = type_cache.mk(value, scope);

    match value {
        ValueInfo::Scalar(scalar) => match *scalar {
            types::ScalarInfo::Bool(Some(b)) => Expr::Bool(b),
            types::ScalarInfo::Int(Some(i), flags) => {
                if flags.inf() && i == i64::MAX {
                    ident("INT_INFINITY")
                } else if flags.neg_inf() && i == i64::MIN + 1 {
                    ident("INT_NEG_INFINITY")
                } else if flags.nan() && i == i64::MIN {
                    ident("INT_NAN")
                } else {
                    Expr::Int(i)
                }
            }
            types::ScalarInfo::Float(Some(f), _) => Expr::Double(f),
            types::ScalarInfo::Char(Some(c)) => Expr::UInt(u64::from(c)),
            _ => panic!("Attempted to materialize indeterminate constant"),
        },
        ValueInfo::Array(array) => {
            let types::ArrayInfo::Known {
                value: types::ArrayValue { shape, data },
                ..
            } = &**array
            else {
                panic!("Attempted to materialize indeterminate constant")
            };

            let data_value = Expr::new_init_struct_designated(
                ["rc", "data"].map(str::to_owned).to_vec(),
                vec![
                    ident("RC_IMMORTAL"),
                    Expr::new_init_arr_in_order(
                        data.iter()
                            .map(|v| constant(v, type_cache, scope))
                            .collect(),
                    ),
                ],
            );

            let mut data_n = 0;
            for stmt in &scope.global_stmts {
                if let GlobalStatement::Variable(v) = stmt
                    && let Some(n_str) = v.name.strip_prefix("data")
                    && let Ok(n) = n_str.parse::<u32>()
                {
                    data_n = data_n.max(n + 1);
                }
            }
            let data_name = format!("data{data_n}");

            let data_stmt = GlobalStatement::Variable(
                VariableBuilder::new(
                    data_name.clone(),
                    make_const(type_cache.get(&typ.inners[0]).typ),
                )
                .value(data_value)
                .make_static()
                .build(),
            );
            scope.global_stmts.push(data_stmt);

            cast(
                typ.typ,
                Expr::new_init_struct_designated(
                    ["ptr", "dims"].map(str::to_owned).to_vec(),
                    vec![
                        addr(ident(data_name)),
                        Expr::new_init_arr_in_order(
                            shape.iter().map(|dim| Expr::UInt(*dim as u64)).collect(),
                        ),
                    ],
                ),
            )
        }
        ValueInfo::Map(_) => todo!(),
        ValueInfo::Struct(_) => todo!(),
        ValueInfo::Enum(_) => todo!(),
    }
}

pub fn init_arr(
    var_name: impl ToString,
    inner_type: Type,
    elem_type: Type,
    len_expr: Expr,
    block: &mut Block,
) -> Expr {
    let ptr_expr = var(
        var_name,
        Type::ptr(inner_type.clone()),
        Some(malloc(add(
            sizeof(inner_type),
            mul(sizeof(elem_type), len_expr),
        ))),
        block,
    );
    block.stmts.push(call_stmt(
        "atomic_init",
        [addr(arrow(ptr_expr.clone(), "rc")), Expr::UInt(1)],
    ));
    ptr_expr
}
