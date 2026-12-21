use petgraph::visit::EdgeRef;
use tamago::{BinOp, Expr, Scope, UnaryOp};

use super::TypeCache;
use crate::tir::{self, ValueInfo, types::ScalarInfo};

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
    use uiua::Primitive as Pr;
    Some(match node {
        N::TirOp(tir::TirOp::CastNum { to, .. }) => {
            let out_entry = type_cache.mk(&ValueInfo::Scalar(*to), scope);
            Box::new(move |expr| Expr::new_cast(out_entry.typ.clone(), expr))
        }
        N::FuncPrim(P::Prim(Pr::Not)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => Expr::new_unary(expr, UnaryOp::LogicNeg),
                ScalarInfo::Int(_, _) | ScalarInfo::Float(_) => {
                    Expr::new_binary(Expr::Int(1), BinOp::Sub, expr)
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
                t @ (ScalarInfo::Int(_, _) | ScalarInfo::Float(_)) => {
                    let expr = Expr::new_binary(
                        Expr::new_binary(expr.clone(), BinOp::GT, Expr::Int(0)),
                        BinOp::Sub,
                        Expr::new_binary(expr, BinOp::LT, Expr::Int(0)),
                    );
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
                ScalarInfo::Int(_, _) | ScalarInfo::Float(_) => Expr::new_unary(expr, UnaryOp::Neg),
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
                ScalarInfo::Int(_, _) => {
                    Expr::new_fn_call_with_name("imaxabs".to_owned(), vec![expr])
                }
                ScalarInfo::Float(_) => Expr::new_fn_call_with_name("fabs".to_owned(), vec![expr]),
                ScalarInfo::Char(_) => todo!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Sqrt)) => {
            Box::new(move |expr| match in_info.scalar_type().unwrap() {
                ScalarInfo::Bool(_) => expr,
                ScalarInfo::Float(_) => Expr::new_fn_call_with_name("sqrt".to_owned(), vec![expr]),
                _ => unreachable!(),
            })
        }
        N::FuncPrim(P::Prim(Pr::Exp)) => {
            Box::new(move |expr| Expr::new_fn_call_with_name("exp".to_owned(), vec![expr]))
        }
        N::FuncPrim(P::Prim(Pr::Sin)) => {
            Box::new(move |expr| Expr::new_fn_call_with_name("sin".to_owned(), vec![expr]))
        }
        N::FuncPrim(P::Prim(Pr::Cos)) => {
            Box::new(move |expr| Expr::new_fn_call_with_name("cos".to_owned(), vec![expr]))
        }
        N::FuncPrim(P::Prim(Pr::Tan)) => {
            Box::new(move |expr| Expr::new_fn_call_with_name("tan".to_owned(), vec![expr]))
        }
        N::FuncPrim(P::Prim(Pr::SinH)) => {
            Box::new(move |expr| Expr::new_fn_call_with_name("sinh".to_owned(), vec![expr]))
        }
        N::FuncPrim(P::Prim(Pr::CosH)) => {
            Box::new(move |expr| Expr::new_fn_call_with_name("cosh".to_owned(), vec![expr]))
        }
        N::FuncPrim(P::Prim(Pr::TanH)) => {
            Box::new(move |expr| Expr::new_fn_call_with_name("tanh".to_owned(), vec![expr]))
        }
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
                ScalarInfo::Float(_) => Expr::new_cast(
                    out_type.clone(),
                    Expr::new_fn_call_with_name(func_name.to_owned(), vec![expr]),
                ),
                ScalarInfo::Char(_) => todo!(),
            })
        }
        _ => return None,
    })
}
