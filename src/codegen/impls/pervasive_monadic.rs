use petgraph::visit::EdgeRef;
use tamago::{BinOp, Block, Expr, Scope, Statement, UnaryOp};

use crate::{
    codegen::{
        CompileContext, TypeCache,
        utils::{
            add, arrow, assign, call, cast, counting_for, dot, elem_count, eq, gt, gte, ident,
            index, init_arr, lt, lte, memcpy, mul, or, size_t, sizeof, sub, var,
        },
    },
    tir::{
        self, ValueInfo,
        types::{NumFlags, ScalarInfo},
    },
};

pub fn get_scalar_func<'a>(
    node_idx: petgraph::stable_graph::NodeIndex,
    tir_func: &'a tir::Function,
    type_cache: &mut TypeCache,
    scope: &mut Scope,
) -> Option<Box<dyn Fn(Expr) -> Expr + 'a>> {
    let node = &tir_func.graph[node_idx];
    let dep_edge = tir_func.graph.edges(node_idx).next().unwrap();
    let in_info = &tir_func.node_metas[&dep_edge.target()][dep_edge.weight().0];
    let out_info = &tir_func.node_metas[&node_idx][0];
    use tir::Node as N;
    use tir::Prim as P;
    use uiua::ImplPrimitive as Ip;
    use uiua::Primitive as Pr;
    Some(match node {
        N::TirOp(tir::TirOp::CastNum { to, .. }) => {
            let out_entry = type_cache.mk(&ValueInfo::Scalar(*to), scope);
            Box::new(move |expr| cast(out_entry.typ.clone(), expr))
        }
        N::FuncPrim(P::Prim(Pr::Not)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => Expr::new_unary(expr, UnaryOp::LogicNeg),
                ScalarInfo::Int(.., NumFlags::NONE) | ScalarInfo::Float(..) => {
                    sub(Expr::Int(1), expr)
                }
                ScalarInfo::Int(.., flags) => {
                    let mut not_expr = sub(Expr::Int(1), expr.clone());
                    if flags.nan() {
                        not_expr = Expr::new_ternary(
                            eq(expr.clone(), ident("INT_NAN")),
                            expr.clone(),
                            not_expr,
                        );
                    }
                    if let Some(inf_checker) = [
                        (flags.inf(), "INT_INFINITY"),
                        (flags.neg_inf(), "INT_NEG_INFINITY"),
                    ]
                    .into_iter()
                    .filter_map(|(flag, check)| {
                        flag.then_some(eq(expr.clone(), ident(check.to_owned())))
                    })
                    .reduce(or)
                    {
                        not_expr = Expr::new_ternary(
                            inf_checker,
                            Expr::new_unary(expr.clone(), UnaryOp::Neg),
                            not_expr,
                        );
                    }
                    not_expr
                }
                _ => unreachable!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Sign)) => {
            let out_type = type_cache
                .mk(&ValueInfo::Scalar(out_info.scalar_type().unwrap()), scope)
                .typ;
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => expr,
                t @ (ScalarInfo::Int(..) | ScalarInfo::Float(..)) => {
                    let mut sign_expr = sub(
                        gt(expr.clone(), Expr::Int(0)),
                        lt(expr.clone(), Expr::Int(0)),
                    );
                    if let ScalarInfo::Float(..) = t {
                        cast(out_type.clone(), sign_expr)
                    } else if let ScalarInfo::Int(_, flags) = t {
                        if flags.nan() {
                            sign_expr = Expr::new_ternary(
                                eq(expr.clone(), ident("INT_NAN")),
                                expr,
                                sign_expr,
                            );
                        }
                        sign_expr
                    } else {
                        expr
                    }
                }
                ScalarInfo::Char(_) => sub(is_capital(expr.clone()), is_lowercase(expr)),
            })
        }
        N::FuncPrim(P::Prim(Pr::Neg)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Int(_, NumFlags::NONE) | ScalarInfo::Float(..) => {
                    Expr::new_unary(expr, UnaryOp::Neg)
                }
                ScalarInfo::Int(_, flags) => {
                    let mut neg_expr = Expr::new_unary(expr.clone(), UnaryOp::Neg);
                    if flags.nan() {
                        neg_expr =
                            Expr::new_ternary(eq(expr.clone(), ident("INT_NAN")), expr, neg_expr);
                    }
                    neg_expr
                }
                ScalarInfo::Char(_) => add(
                    expr.clone(),
                    mul(
                        sub(is_capital(expr.clone()), is_lowercase(expr)),
                        Expr::Int(32),
                    ),
                ),
                _ => unreachable!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Reciprocal)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => Expr::new_ternary(expr, Expr::Int(1), Expr::Int(i64::MAX)),
                ScalarInfo::Float(..) => Expr::new_binary(Expr::Int(1), BinOp::Div, expr),
                _ => unreachable!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Abs)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => expr,
                ScalarInfo::Int(_, flags) => {
                    let mut abs_expr = call("imaxabs", [expr.clone()]);
                    if flags.nan() {
                        abs_expr =
                            Expr::new_ternary(eq(expr.clone(), ident("INT_NAN")), expr, abs_expr);
                    }
                    abs_expr
                }
                ScalarInfo::Float(..) => call("fabs", [expr]),
                ScalarInfo::Char(_) => sub(expr.clone(), mul(is_lowercase(expr), Expr::Int(32))),
            })
        }
        N::FuncPrim(P::Prim(Pr::Sqrt)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => expr,
                ScalarInfo::Float(..) => call("sqrt", [expr]),
                _ => unreachable!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Exp)) => Box::new(|expr| call("exp", [expr])),
        N::FuncPrim(P::Prim(Pr::Sin)) => Box::new(|expr| call("sin", [expr])),
        N::FuncPrim(P::Prim(Pr::Cos)) => Box::new(|expr| call("cos", [expr])),
        N::FuncPrim(P::Prim(Pr::Tan)) => Box::new(|expr| call("tan", [expr])),
        N::FuncPrim(P::Prim(Pr::SinH)) => Box::new(|expr| call("sinh", [expr])),
        N::FuncPrim(P::Prim(Pr::CosH)) => Box::new(|expr| call("cosh", [expr])),
        N::FuncPrim(P::Prim(Pr::TanH)) => Box::new(|expr| call("tanh", [expr])),
        N::FuncPrim(P::Prim(pr @ (Pr::Floor | Pr::Ceil | Pr::Round))) => {
            let out_type = type_cache
                .mk(&ValueInfo::Scalar(out_info.scalar_type().unwrap()), scope)
                .typ;
            let func_name = match pr {
                Pr::Floor => "floor",
                Pr::Ceil => "ceil",
                Pr::Round => "round",
                _ => unreachable!(),
            };
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) | ScalarInfo::Int(..) => expr,
                ScalarInfo::Float(_, flags) => {
                    let mut round_expr = cast(out_type.clone(), call(func_name, [expr.clone()]));
                    if flags.inf() {
                        round_expr = Expr::new_ternary(
                            eq(expr.clone(), ident("INFINITY")),
                            ident("INT_INFINITY"),
                            round_expr,
                        );
                    }
                    if flags.neg_inf() {
                        round_expr = Expr::new_ternary(
                            eq(expr.clone(), ident("-INFINITY")),
                            ident("INT_NEG_INFINITY"),
                            round_expr,
                        );
                    }
                    if flags.nan() {
                        round_expr =
                            Expr::new_ternary(call("isnan", [expr]), ident("INT_NAN"), round_expr);
                    }
                    round_expr
                }
                ScalarInfo::Char(_) => todo!(),
            })
        }
        N::FuncPrim(P::Impl(Ip::Ln)) => Box::new(|expr| call("log", [expr])),
        N::FuncPrim(P::Impl(Ip::Log2)) => Box::new(|expr| call("log2", [expr])),
        N::FuncPrim(P::Impl(Ip::Log10)) => Box::new(|expr| call("log10", [expr])),
        N::FuncPrim(P::Impl(Ip::ASin)) => Box::new(|expr| call("asin", [expr])),
        N::FuncPrim(P::Impl(Ip::ACos)) => Box::new(|expr| call("acos", [expr])),
        N::FuncPrim(P::Impl(Ip::ATan)) => Box::new(|expr| call("atan", [expr])),
        N::FuncPrim(P::Impl(Ip::ASinH)) => Box::new(|expr| call("asinh", [expr])),
        N::FuncPrim(P::Impl(Ip::ACosH)) => Box::new(|expr| call("acosh", [expr])),
        N::FuncPrim(P::Impl(Ip::ATanH)) => Box::new(|expr| call("atanh", [expr])),
        _ => return None,
    })
}

pub fn pervasive_monadic_new_alloc_impl(
    scalar_func: impl Fn(Expr) -> Expr,
    var_name: String,
    input_expr: Expr,
    input_info: &ValueInfo,
    output_info: &ValueInfo,
    ctx: &mut CompileContext,
) -> Expr {
    let in_entry = ctx.tmk(input_info);
    let out_entry = ctx.tmk(output_info);

    match input_info {
        ValueInfo::Scalar(_) => var(
            var_name,
            out_entry.typ.clone(),
            Some(scalar_func(input_expr)),
            ctx.block,
        ),
        ValueInfo::Array(in_array_info) => {
            let ValueInfo::Array(out_array_info) = output_info else {
                unreachable!()
            };

            let mut block = Block::new().build();

            let input_expr = var("input", in_entry.typ.clone(), Some(input_expr), &mut block);

            let rank = in_array_info.sym_shape().unwrap().len();

            let len_expr = elem_count(input_expr.clone(), rank, &mut block);

            let in_inner_entry = ctx.tget(&in_entry.inners[0]);
            let in_elem_entry = ctx.tget(&in_inner_entry.inners[0]);
            let out_inner_entry = ctx.tget(&out_entry.inners[0]);
            let out_elem_entry = ctx.tget(&out_inner_entry.inners[0]);

            let ptr_expr = init_arr(
                "new_ptr",
                out_inner_entry.typ,
                out_elem_entry.typ,
                len_expr.clone(),
                &mut block,
            );

            let i_expr = ident("i");

            let mut for_block = Block::new().build();
            let elem_in_expr = var(
                "elem_in",
                in_elem_entry.typ,
                Some(index(
                    arrow(dot(input_expr.clone(), "ptr"), "data"),
                    i_expr.clone(),
                )),
                &mut for_block,
            );
            let mut sub_ctx = ctx.with_block(&mut for_block);
            pervasive_monadic_new_alloc_impl(
                scalar_func,
                "elem_out".to_owned(),
                elem_in_expr,
                in_array_info.element_type(),
                out_array_info.element_type(),
                &mut sub_ctx,
            );
            for_block.stmts.push(assign(
                index(arrow(ptr_expr.clone(), "data"), i_expr.clone()),
                ident("elem_out"),
            ));

            block
                .stmts
                .push(counting_for(len_expr, |_| Statement::Block(for_block)));

            let var_expr = var(var_name, out_entry.typ, None, ctx.block);
            block
                .stmts
                .push(assign(dot(var_expr.clone(), "ptr"), ptr_expr));
            memcpy(
                dot(var_expr.clone(), "dims"),
                dot(input_expr, "dims"),
                mul(sizeof(size_t()), Expr::UInt(rank as u64)),
                &mut block,
            );
            ctx.block.stmts.push(Statement::Block(block));

            var_expr
        }
        ValueInfo::Map(_) => todo!(),
        ValueInfo::Struct(_) => todo!(),
        ValueInfo::Enum(_) => todo!(),
    }
}

fn is_capital(expr: Expr) -> Expr {
    Expr::new_binary(
        gte(expr.clone(), Expr::Char('A')),
        BinOp::And,
        lte(expr, Expr::Char('Z')),
    )
}
fn is_lowercase(expr: Expr) -> Expr {
    Expr::new_binary(
        gte(expr.clone(), Expr::Char('a')),
        BinOp::And,
        lte(expr, Expr::Char('z')),
    )
}
