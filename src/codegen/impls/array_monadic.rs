use tamago::{BaseType, Block, Expr, IfBuilder, Statement, Type};

use crate::{
    codegen::{
        CompileContext, ExceptionContext, constant,
        exception::ExceptionKind,
        utils::{
            add, arrow, assign, call, call_stmt, cast, counting_for, dot, eq, index, init_arr, lt,
            memcpy, mul, size_t, sizeof, sub, var,
        },
    },
    tir::{
        self, ValueInfo,
        types::{self, NumFlags},
    },
};

type ArrayMonadicImplFn =
    fn(&ValueInfo, Expr, &ValueInfo, Expr, &mut CompileContext, ExceptionContext);
pub fn get_impl(node: &tir::Node) -> Option<ArrayMonadicImplFn> {
    use tir::Node as N;
    use tir::Prim as P;
    use uiua::Primitive as Pr;
    Some(match node {
        N::FuncPrim(P::Prim(Pr::Len)) => len,
        N::FuncPrim(P::Prim(Pr::Shape)) => shape,
        N::FuncPrim(P::Prim(Pr::Range)) => range,
        N::FuncPrim(P::Prim(Pr::First)) => first,
        _ => return None,
    })
}

pub fn len(
    in_info: &ValueInfo,
    in_expr: Expr,
    _out_info: &ValueInfo,
    out_expr: Expr,
    ctx: &mut CompileContext,
    _ex_ctx: ExceptionContext,
) {
    match in_info {
        ValueInfo::Scalar(_) => ctx.block.stmts.push(assign(out_expr, Expr::Int(1))),
        ValueInfo::Array(_) => ctx
            .block
            .stmts
            .push(assign(out_expr, index(dot(in_expr, "dims"), Expr::UInt(0)))),
        _ => todo!(),
    }
}

pub fn shape(
    in_info: &ValueInfo,
    in_expr: Expr,
    out_info: &ValueInfo,
    out_expr: Expr,
    ctx: &mut CompileContext,
    _ex_ctx: ExceptionContext,
) {
    let out_entry = ctx.tmk(out_info);
    let out_inner_entry = ctx.tget(&out_entry.inners[0]);
    let out_elem_entry = ctx.tget(&out_inner_entry.inners[0]);

    match in_info {
        ValueInfo::Scalar(_) => {
            ctx.block.stmts.push(assign(
                out_expr,
                constant(
                    &ValueInfo::from(types::ArrayInfo::Known {
                        element_type: ValueInfo::Scalar(types::ScalarInfo::Bool(Some(false))),
                        value: types::ArrayValue {
                            shape: vec![0],
                            data: Vec::new(),
                        },
                    }),
                    ctx.type_cache,
                    ctx.scope,
                ),
            ));
        }
        ValueInfo::Array(array_info) => {
            let rank = array_info.sym_shape().unwrap().len();
            let ptr_expr = init_arr(
                "new_ptr",
                out_inner_entry.typ,
                out_elem_entry.typ,
                Expr::UInt(rank as u64),
                ctx.block,
            );
            ctx.block
                .stmts
                .push(counting_for(Expr::UInt(rank as u64), |i_expr| {
                    assign(
                        index(arrow(ptr_expr.clone(), "data"), i_expr.clone()),
                        index(dot(in_expr, "dims"), i_expr.clone()),
                    )
                }));
            ctx.block
                .stmts
                .push(assign(dot(out_expr.clone(), "ptr"), ptr_expr));
            ctx.block.stmts.push(assign(
                index(dot(out_expr.clone(), "dims"), Expr::UInt(0)),
                Expr::UInt(rank as u64),
            ));
        }
        _ => todo!(),
    }
}

pub fn range(
    in_info: &ValueInfo,
    in_expr: Expr,
    out_info: &ValueInfo,
    out_expr: Expr,
    ctx: &mut CompileContext,
    _ex_ctx: ExceptionContext,
) {
    match in_info {
        ValueInfo::Scalar(scalar_info) => match scalar_info {
            types::ScalarInfo::Bool(_) => {
                let bool = ctx.tmk(in_info).typ;
                let out_entry = ctx.tmk(out_info);
                let inner_type = ctx.tget(&out_entry.inners[0]).typ;
                let ptr_expr = init_arr("ptr", inner_type, bool, in_expr.clone(), ctx.block);
                let if_stmt = IfBuilder::new(in_expr.clone())
                    .statement_to_then(assign(
                        index(arrow(ptr_expr.clone(), "data"), Expr::Int(0)),
                        Expr::Int(0),
                    ))
                    .build();
                ctx.block.stmts.push(Statement::If(if_stmt));
                ctx.block
                    .stmts
                    .push(assign(dot(out_expr.clone(), "ptr"), ptr_expr));
                ctx.block.stmts.push(assign(
                    index(dot(out_expr.clone(), "dims"), Expr::UInt(0)),
                    in_expr,
                ));
            }
            types::ScalarInfo::Int(_, NumFlags::NONE) => {
                let int = ctx.tmk(in_info).typ;
                let out_entry = ctx.tmk(out_info);

                let mag_expr = var(
                    "mag",
                    int.clone(),
                    Some(cast(size_t(), call("imaxabs", [in_expr.clone()]))),
                    ctx.block,
                );
                let neg_expr = var(
                    "neg",
                    Type::base(BaseType::Bool),
                    Some(lt(in_expr, Expr::Int(0))),
                    ctx.block,
                );
                let inner_type = ctx.tget(&out_entry.inners[0]).typ;
                let ptr_expr =
                    init_arr("ptr", inner_type, int.clone(), mag_expr.clone(), ctx.block);
                ctx.block
                    .stmts
                    .push(counting_for(mag_expr.clone(), |i_expr| {
                        let lhs_expr = index(arrow(ptr_expr.clone(), "data"), i_expr.clone());
                        let i_cast_expr = cast(int, i_expr);
                        Statement::If(
                            IfBuilder::new(neg_expr)
                                .statement_to_then(assign(
                                    lhs_expr.clone(),
                                    sub(Expr::Int(-1), i_cast_expr.clone()),
                                ))
                                .other(
                                    Block::new()
                                        .statement(assign(lhs_expr, i_cast_expr))
                                        .build(),
                                )
                                .build(),
                        )
                    }));
                ctx.block
                    .stmts
                    .push(assign(dot(out_expr.clone(), "ptr"), ptr_expr));
                ctx.block.stmts.push(assign(
                    index(dot(out_expr.clone(), "dims"), Expr::UInt(0)),
                    mag_expr,
                ));
            }
            _ => todo!(),
        },
        _ => todo!(),
    }
}

pub fn first(
    in_info: &ValueInfo,
    in_expr: Expr,
    out_info: &ValueInfo,
    out_expr: Expr,
    ctx: &mut CompileContext,
    ex_ctx: ExceptionContext,
) {
    match in_info {
        ValueInfo::Scalar(_) => ctx.block.stmts.push(assign(out_expr, in_expr)),
        ValueInfo::Array(in_array_info) => {
            let exception_if = IfBuilder::new_with_then(
                eq(
                    index(dot(in_expr.clone(), "dims"), Expr::UInt(0)),
                    Expr::UInt(0),
                ),
                {
                    ExceptionKind::IndexOob {
                        index: Expr::UInt(0),
                        len: Expr::UInt(0),
                    }
                    .at(&ctx.tir.spans[ex_ctx.span_i])
                    .block(ex_ctx.return_status_expr.clone(), ctx, ex_ctx)
                },
            )
            .build();
            ctx.block.stmts.push(Statement::If(exception_if));

            let in_rank = in_array_info.sym_shape().unwrap().len();
            if in_rank > 1 {
                let out_rank = in_rank - 1;
                let out_entry = ctx.tmk(out_info);
                let out_inner_entry = ctx.tget(&out_entry.inners[0]);
                let out_elem_entry = ctx.tget(&out_inner_entry.inners[0]);
                let row_len_expr = var(
                    "row_len",
                    size_t(),
                    Some(call(
                        "elem_count",
                        [
                            add(dot(in_expr.clone(), "dims"), Expr::UInt(1)),
                            Expr::UInt(out_rank as u64),
                        ],
                    )),
                    ctx.block,
                );
                let ptr_expr = init_arr(
                    "new_ptr",
                    out_inner_entry.typ,
                    out_elem_entry.typ.clone(),
                    row_len_expr.clone(),
                    ctx.block,
                );
                memcpy(
                    arrow(ptr_expr.clone(), "data"),
                    arrow(dot(in_expr.clone(), "ptr"), "data"),
                    mul(row_len_expr.clone(), sizeof(out_elem_entry.typ)),
                    ctx.block,
                );
                ctx.block
                    .stmts
                    .push(assign(dot(out_expr.clone(), "ptr"), ptr_expr));
                memcpy(
                    dot(out_expr.clone(), "dims"),
                    add(dot(in_expr, "dims"), Expr::UInt(1)),
                    mul(Expr::UInt(out_rank as u64), sizeof(size_t())),
                    ctx.block,
                );

                if let Some(elem_retain) = out_elem_entry.retain {
                    let for_stmt = counting_for(row_len_expr, |i_expr| {
                        call_stmt(
                            elem_retain,
                            [
                                index(arrow(dot(out_expr, "ptr"), "data"), i_expr),
                                Expr::UInt(1),
                            ],
                        )
                    });
                    ctx.block.stmts.push(for_stmt);
                }
            } else {
                ctx.block.stmts.push(assign(
                    out_expr.clone(),
                    index(arrow(dot(in_expr, "ptr"), "data"), Expr::UInt(0)),
                ));

                if let Some(elem_retain) = ctx.tmk(out_info).retain {
                    let for_stmt = call_stmt(elem_retain, [out_expr, Expr::UInt(1)]);
                    ctx.block.stmts.push(for_stmt);
                }
            }
        }
        _ => todo!(),
    }
}
