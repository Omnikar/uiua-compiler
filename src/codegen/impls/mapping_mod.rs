use itertools::Itertools;
use tamago::{Block, Expr, If, Statement};

use crate::{
    codegen::{
        CompileContext, ExceptionContext,
        exception::ExceptionKind,
        translate_function,
        utils::{
            add, arrow, assign, call, call_stmt, counting_for, counting_for_with_init, dot, ident,
            index, init_arr, memcpy, memset, mul, neq, size_t, sizeof, sub, var,
        },
    },
    tir::{self, ValueInfo, types::ArrayInfo},
};

pub fn rows<'a>(
    tir_func: &tir::Function,
    in_infos: impl IntoIterator<Item = &'a ValueInfo>,
    in_exprs: impl IntoIterator<Item = Expr>,
    out_infos: impl IntoIterator<Item = &'a ValueInfo>,
    out_exprs: impl IntoIterator<Item = Expr>,
    ctx: &mut CompileContext,
    ex_ctx: ExceptionContext,
) {
    let in_infos = in_infos.into_iter().collect_vec();
    let out_infos = out_infos.into_iter().collect_vec();

    let in_exprs = in_exprs.into_iter().collect_vec();
    let out_exprs = out_exprs.into_iter().collect_vec();

    let Some(row_count_source_i) = in_infos.iter().position(|info| match info {
        ValueInfo::Scalar(_) => false,
        ValueInfo::Array(array_info) => array_info
            .sym_shape()
            .unwrap()
            .first()
            .is_some_and(|ax| ax.as_const() != Some(1)),
        _ => todo!(),
    }) else {
        todo!("Inline the function when the inputs are scalars")
    };

    let row_count_expr = match &in_infos[row_count_source_i] {
        ValueInfo::Scalar(_) => unreachable!(),
        ValueInfo::Array(_) => index(
            dot(in_exprs[row_count_source_i].clone(), "dims"),
            Expr::UInt(0),
        ),
        _ => todo!(),
    };

    let mut out_collector_ptrs = Vec::new();
    for (out_i, out_info) in tir_func.meta.outputs.iter().enumerate() {
        let out_collector_entry = ctx.tmk(&ValueInfo::from(ArrayInfo::Ranked {
            element_type: out_info.clone(),
            shape: vec![crate::tir::Expr::new_var()],
        }));
        out_collector_ptrs.push(init_arr(
            format!("rows_out_collector{out_i}"),
            ctx.tget(&out_collector_entry.inners[0]).typ,
            ctx.tmk(out_info).typ,
            row_count_expr.clone(),
            ctx.block,
        ));
    }

    let rows_for = counting_for(row_count_expr.clone(), |i_expr| {
        let mut for_block = Block::new().build();

        for (in_i, (in_info, in_expr)) in in_infos.iter().copied().zip(in_exprs).enumerate() {
            let in_row_entry = ctx.tmk(&tir_func.meta.inputs[in_i]);

            let in_row_expr = match in_info {
                ValueInfo::Array(array_info)
                    if let [len, rest @ ..] = &*array_info.sym_shape().unwrap()
                        && len.as_const() != Some(1) =>
                {
                    // TODO: Invoke retain
                    if rest.is_empty() {
                        index(arrow(dot(in_expr, "ptr"), "data"), i_expr.clone())
                    } else {
                        let row_entry = ctx.tmk(&tir_func.meta.inputs[in_i]);
                        let row_inner_entry = ctx.tget(&row_entry.inners[0]);
                        let row_elem_entry = ctx.tget(&row_inner_entry.inners[0]);
                        let elem_count_expr = var(
                            format!("rows_in_row{in_i}_elem_count"),
                            size_t(),
                            Some(call(
                                "elem_count",
                                [
                                    add(dot(in_expr.clone(), "dims"), Expr::Int(1)),
                                    Expr::UInt(rest.len() as u64),
                                ],
                            )),
                            ctx.block,
                        );
                        let row_ptr_expr = init_arr(
                            format!("in_row_data{in_i}"),
                            row_inner_entry.typ,
                            row_elem_entry.typ.clone(),
                            elem_count_expr.clone(),
                            &mut for_block,
                        );
                        memcpy(
                            arrow(row_ptr_expr.clone(), "data"),
                            add(
                                arrow(dot(in_expr.clone(), "ptr"), "data"),
                                mul(elem_count_expr.clone(), i_expr.clone()),
                            ),
                            mul(sizeof(row_elem_entry.typ), elem_count_expr),
                            &mut for_block,
                        );
                        let in_row_expr =
                            var(format!("in_row{in_i}"), row_entry.typ, None, &mut for_block);
                        for_block
                            .stmts
                            .push(assign(dot(in_row_expr.clone(), "ptr"), row_ptr_expr));
                        memcpy(
                            dot(in_row_expr.clone(), "dims"),
                            add(dot(in_expr, "dims"), Expr::Int(1)),
                            mul(sizeof(size_t()), Expr::UInt(rest.len() as u64)),
                            &mut for_block,
                        );
                        in_row_expr
                    }
                }
                ValueInfo::Scalar(_) | ValueInfo::Array(_) => {
                    let fixed_expr = if let ValueInfo::Array(array_info) = in_info {
                        let rank = array_info.sym_shape().unwrap().len();
                        if rank > 1 {
                            let expr = var(
                                format!("fixed{in_i}"),
                                in_row_entry.typ.clone(),
                                None,
                                ctx.block,
                            );
                            ctx.block.stmts.push(assign(
                                dot(expr.clone(), "ptr"),
                                dot(in_expr.clone(), "ptr"),
                            ));
                            memcpy(
                                dot(expr.clone(), "dims"),
                                add(dot(in_expr, "dims"), Expr::Int(1)),
                                mul(sizeof(size_t()), Expr::UInt(rank as u64 - 1)),
                                ctx.block,
                            );
                            expr
                        } else {
                            index(arrow(dot(in_expr, "ptr"), "data"), Expr::UInt(0))
                        }
                    } else {
                        in_expr.clone()
                    };
                    if let Some(retain) = in_row_entry.retain {
                        ctx.block.stmts.push(call_stmt(
                            retain,
                            [
                                fixed_expr.clone(),
                                sub(row_count_expr.clone(), Expr::Int(1)),
                            ],
                        ));
                    }
                    fixed_expr
                }
                _ => todo!(),
            };

            var(
                ident(format!("val0_{in_i}")),
                in_row_entry.typ,
                Some(in_row_expr),
                &mut for_block,
            );
        }

        // TODO: Handle return status
        let (out_row_exprs, inner_return_status_expr) =
            translate_function(tir_func, &mut ctx.with_block(&mut for_block));

        for (ptr, out_row_expr) in out_collector_ptrs.iter().zip(out_row_exprs) {
            for_block.stmts.push(assign(
                index(arrow(ptr.clone(), "data"), i_expr.clone()),
                out_row_expr,
            ));
        }

        Statement::Block(for_block)
    });

    ctx.block.stmts.push(rows_for);

    // Collapse collector arrays

    for (out_i, (out_info, out_row_info, out_expr, out_collector_ptr)) in itertools::multizip((
        out_infos,
        &tir_func.meta.outputs,
        out_exprs,
        out_collector_ptrs,
    ))
    .enumerate()
    {
        let out_entry = ctx.tmk(out_info);
        let out_inner_entry = ctx.tget(&out_entry.inners[0]);
        let out_elem_entry = ctx.tget(&out_inner_entry.inners[0]);

        match out_info {
            ValueInfo::Scalar(_) => todo!(),
            ValueInfo::Array(array_info) => {
                let rank = array_info.sym_shape().unwrap().len();
                memset(
                    dot(out_expr.clone(), "dims"),
                    Expr::UInt(0),
                    mul(sizeof(size_t()), Expr::UInt(rank as u64)),
                    ctx.block,
                );
                ctx.block.stmts.push(assign(
                    index(dot(out_expr.clone(), "dims"), Expr::UInt(0)),
                    row_count_expr.clone(),
                ));
            }
            _ => todo!(),
        }
        match out_row_info {
            ValueInfo::Scalar(_) => {
                ctx.block
                    .stmts
                    .push(assign(dot(out_expr, "ptr"), out_collector_ptr));
            }
            ValueInfo::Array(array_info) => {
                let row_rank = array_info.sym_shape().unwrap().len();

                // TODO: Some sort of handling for zero rows
                // ctx.block.stmts.push(Statement::If(
                //     If::new(gt(row_count_expr.clone(), Expr::UInt(0)))
                //         .statement_to_then(counting_for(
                //             Expr::
                //         ))
                //         .build(),
                // ));

                if row_rank > 0 {
                    memcpy(
                        add(dot(out_expr.clone(), "dims"), Expr::Int(1)),
                        dot(
                            index(arrow(out_collector_ptr.clone(), "data"), Expr::UInt(0)),
                            "dims",
                        ),
                        mul(sizeof(size_t()), Expr::UInt(row_rank as u64)),
                        ctx.block,
                    );

                    let check_shapes = counting_for(Expr::UInt(row_rank as u64), |ax_i_expr| {
                        let expected_ax_expr = index(
                            dot(out_expr.clone(), "dims"),
                            add(ax_i_expr.clone(), Expr::Int(1)),
                        );
                        counting_for_with_init(
                            Expr::UInt(1),
                            row_count_expr.clone(),
                            |row_i_expr| {
                                let found_ax_expr = index(
                                    dot(
                                        index(arrow(out_collector_ptr.clone(), "data"), row_i_expr),
                                        "dims",
                                    ),
                                    ax_i_expr.clone(),
                                );
                                let exception = ExceptionKind::ShapeMismatch {
                                    axis_i: ax_i_expr.clone(),
                                    lhs_len: expected_ax_expr.clone(),
                                    rhs_len: found_ax_expr.clone(),
                                };
                                let if_block = exception.at(&ctx.tir.spans[ex_ctx.span_i]).block(
                                    ex_ctx.return_status_expr.clone(),
                                    &mut *ctx,
                                    ex_ctx,
                                );
                                Statement::If(
                                    If::new(neq(expected_ax_expr.clone(), found_ax_expr))
                                        .then(if_block)
                                        .build(),
                                )
                            },
                        )
                    });
                    ctx.block.stmts.push(check_shapes);

                    let row_elem_count_expr = var(
                        format!("row_elem_count{out_i}"),
                        size_t(),
                        Some(call(
                            "elem_count",
                            [
                                add(dot(out_expr.clone(), "dims"), Expr::Int(1)),
                                Expr::UInt(row_rank as u64),
                            ],
                        )),
                        ctx.block,
                    );

                    let ptr_expr = init_arr(
                        format!("rows_out_ptr{out_i}"),
                        out_inner_entry.typ,
                        out_elem_entry.typ.clone(),
                        call(
                            "elem_count",
                            [
                                dot(out_expr.clone(), "dims"),
                                Expr::UInt(row_rank as u64 + 1),
                            ],
                        ),
                        ctx.block,
                    );
                    ctx.block
                        .stmts
                        .push(counting_for(row_count_expr.clone(), |row_i_expr| {
                            let mut block = Block::new().build();
                            memcpy(
                                add(
                                    arrow(ptr_expr.clone(), "data"),
                                    mul(row_i_expr.clone(), row_elem_count_expr.clone()),
                                ),
                                arrow(
                                    dot(index(arrow(out_collector_ptr, "data"), row_i_expr), "ptr"),
                                    "data",
                                ),
                                mul(sizeof(out_elem_entry.typ), row_elem_count_expr),
                                &mut block,
                            );
                            Statement::Block(block)
                        }));
                    ctx.block.stmts.push(assign(dot(out_expr, "ptr"), ptr_expr));
                } else {
                    // TODO: Boxes (rank-0 array-of-array)
                }
            }
            _ => todo!(),
        }
    }
}
