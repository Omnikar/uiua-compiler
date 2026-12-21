mod array_monadic;

use petgraph::visit::EdgeRef;
use tamago::{BinOp, Expr, Scope, UnaryOp};

use crate::{
    codegen::{
        CompileContext, TypeCache,
        utils::{call, gt, lt, sub},
    },
    tir::{self, ValueInfo, types::ScalarInfo},
};

pub fn pervasive_monadic<'a>(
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
            Box::new(move |expr| Expr::new_cast(out_entry.typ.clone(), expr))
        }
        N::FuncPrim(P::Prim(Pr::Not)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => Expr::new_unary(expr, UnaryOp::LogicNeg),
                ScalarInfo::Int(..) | ScalarInfo::Float(_) => sub(Expr::Int(1), expr),
                _ => unreachable!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Sign)) => {
            let out_type = type_cache
                .mk(&ValueInfo::Scalar(out_info.scalar_type().unwrap()), scope)
                .typ;
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => expr,
                t @ (ScalarInfo::Int(..) | ScalarInfo::Float(_)) => {
                    let expr = sub(gt(expr.clone(), Expr::Int(0)), lt(expr, Expr::Int(0)));
                    if let ScalarInfo::Float(_) = t {
                        Expr::new_cast(out_type.clone(), expr)
                    } else {
                        expr
                    }
                }
                ScalarInfo::Char(_) => todo!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Neg)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Int(..) | ScalarInfo::Float(_) => Expr::new_unary(expr, UnaryOp::Neg),
                ScalarInfo::Char(_) => todo!(),
                _ => unreachable!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Reciprocal)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => Expr::new_ternary(expr, Expr::Int(1), Expr::Int(i64::MAX)),
                ScalarInfo::Float(_) => Expr::new_binary(Expr::Int(1), BinOp::Div, expr),
                _ => unreachable!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Abs)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => expr,
                ScalarInfo::Int(..) => call("imaxabs", [expr]),
                ScalarInfo::Float(_) => call("fabs", [expr]),
                ScalarInfo::Char(_) => todo!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Sqrt)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => expr,
                ScalarInfo::Float(_) => call("sqrt", [expr]),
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
                ScalarInfo::Float(_) => Expr::new_cast(out_type.clone(), call(func_name, [expr])),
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

type ArrayMonadicImplFn = fn(&ValueInfo, Expr, &ValueInfo, Expr, &mut CompileContext);
pub fn array_monadic(node: &tir::Node) -> Option<ArrayMonadicImplFn> {
    use array_monadic as am;
    use tir::Node as N;
    use tir::Prim as P;
    use uiua::Primitive as Pr;
    Some(match node {
        N::FuncPrim(P::Prim(Pr::Len)) => am::len,
        N::FuncPrim(P::Prim(Pr::Shape)) => am::shape,
        N::FuncPrim(P::Prim(Pr::Range)) => am::range,
        _ => return None,
    })
}
