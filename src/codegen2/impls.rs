use petgraph::visit::EdgeRef;
use tamago::{Expr, Scope, UnaryOp};

use super::TypeCache;
use crate::tir::{self, ValueInfo};

pub fn pervasive_monadic<'a>(
    node_idx: petgraph::stable_graph::NodeIndex,
    tir_func: &tir::Function,
    type_cache: &mut TypeCache,
    scope: &mut Scope,
) -> Option<Box<dyn Fn(Expr) -> Expr + 'a>> {
    let node = &tir_func.graph[node_idx];
    // let dep_edge = tir_func.graph.edges(node_idx).next().unwrap();
    // let in_info = &tir_func.node_metas[&dep_edge.target()][dep_edge.weight().0];
    // let out_info = &tir_func.node_metas[&node_idx][0];
    use tir::Node as N;
    use tir::Prim as P;
    use uiua::Primitive as Pr;
    Some(match node {
        N::TirOp(tir::TirOp::CastNum { to, .. }) => {
            let out_entry = type_cache.mk(&ValueInfo::Scalar(*to), scope);
            Box::new(move |expr| Expr::new_cast(out_entry.typ.clone(), expr))
        }
        N::FuncPrim(P::Prim(Pr::Neg)) => Box::new(|expr| Expr::new_unary(expr, UnaryOp::Neg)),
        N::FuncPrim(P::Prim(Pr::Sqrt)) => {
            Box::new(|expr| Expr::new_fn_call_with_name("sqrt".to_owned(), vec![expr]))
        }
        _ => return None,
    })
}
