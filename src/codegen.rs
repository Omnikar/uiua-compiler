use itertools::Itertools;
use petgraph::visit::EdgeRef;
use std::collections::HashMap;
use std::rc::Rc;
use tamago::{
    BaseType, BinOp, Block, CommentBuilder, DocComment, EncodingPrefix, Expr, Field, Function,
    GlobalStatement, IfBuilder, IncludeBuilder, Macro, ObjMacro, ParameterBuilder, Scope,
    Statement, Struct, Type, TypeBuilder, UnaryOp, VariableBuilder,
};

use crate::{
    codegen::utils::{cast, index},
    tir::{self, Node, Tir, ValueInfo, types},
};
use utils::{
    addr, arrow, assign, call, call_stmt, constant, counting_for, dot, eq, ident, make_const,
    size_t, var,
};

mod exception;
mod utils;
mod impls {
    pub mod pervasive_monadic;
    pub mod array_monadic;
    pub mod mapping_mod;
}

struct CompileContext<'a> {
    block: &'a mut Block,
    scope: &'a mut Scope,
    type_cache: &'a mut TypeCache,
    tir: &'a Tir,
}
impl CompileContext<'_> {
    fn with_block<'a>(&'a mut self, block: &'a mut Block) -> CompileContext<'a> {
        CompileContext {
            block,
            scope: &mut *self.scope,
            type_cache: &mut *self.type_cache,
            tir: self.tir,
        }
    }

    fn tmk(&mut self, value_info: &ValueInfo) -> TypeCacheEntry {
        self.type_cache.mk(value_info, self.scope)
    }

    fn tget(&mut self, name: &str) -> TypeCacheEntry {
        self.type_cache.get(name)
    }

    fn invk_destr(&mut self, expr: Expr, info: &ValueInfo, n: u64) {
        if let Some(destr) = self.tmk(info).destructor {
            self.block
                .stmts
                .push(call_stmt(destr, [expr, Expr::UInt(n)]));
        }
    }

    fn invk_destrs<'a>(
        &mut self,
        owned_vals: impl IntoIterator<Item = (&'a String, &'a (&'a ValueInfo, u64))>,
    ) {
        for (name, (info, n)) in owned_vals {
            if let Some(destr) = self.tmk(info).destructor {
                self.block
                    .stmts
                    .push(call_stmt(destr, [ident(name), Expr::UInt(*n)]));
            }
        }
    }
}

#[derive(Clone, Copy)]
struct ExceptionContext<'a, 'b> {
    return_status_expr: &'a Expr,
    exception_label: &'a str,
    owned_vals: &'a HashMap<String, (&'b ValueInfo, u64)>,
    span_i: usize,
}

pub fn tir_to_c(tir: &Tir) -> Scope {
    let insert_test_outputs = std::env::var("UIUAC_INSERT_TEST_OUTPUTS").as_deref() == Ok("1");

    let mut type_cache = TypeCache::new();

    let mut scope = Scope::new()
        .global_statements(
            [
                "uiua_runtime.h",
                "stdlib.h",
                "stddef.h",
                "stdint.h",
                "stdbool.h",
                "stdatomic.h",
                "stdio.h",
                "string.h",
                "math.h",
                "inttypes.h",
                "limits.h",
            ]
            .map(|s| GlobalStatement::Include(IncludeBuilder::new_system_with_str(s).build()))
            .to_vec(),
        )
        .global_statement(GlobalStatement::Macro(Macro::Obj(
            ObjMacro::new("RC_IMMORTAL".to_owned())
                .value_with_str("SIZE_MAX")
                .build(),
        )))
        .build();

    if insert_test_outputs {
        scope.global_stmts.push(GlobalStatement::Function(
            Function::new("test_output".to_owned(), Type::base(BaseType::Void))
                .param(
                    ParameterBuilder::new_with_str(
                        "ptr",
                        Type::ptr(make_const(Type::base(BaseType::Void))),
                    )
                    .build(),
                )
                .build(),
        ));
        scope.global_stmts.push(GlobalStatement::Function(
            Function::new("test_finish".to_owned(), Type::base(BaseType::Void)).build(),
        ));
    }

    for i in 0..tir.bindings.len() {
        translate_binding(i, tir, &mut scope, &mut type_cache);
    }

    let mut main_block = Block::new().build();

    let (main, _) = tir.main.as_ref().unwrap();
    let (out_exprs, return_status_expr) = translate_function(
        main,
        &mut CompileContext {
            block: &mut main_block,
            scope: &mut scope,
            type_cache: &mut type_cache,
            tir,
        },
    );

    main_block.stmts.push(Statement::If({
        let mut if_builder = exception::exception_handler(return_status_expr.clone());
        if insert_test_outputs {
            if_builder = if_builder
                .statement_to_then(call_stmt("test_output", [return_status_expr.clone()]))
                .statement_to_then(call_stmt("test_finish", []));
        }
        if_builder
            .statement_to_then(call_stmt("free", [return_status_expr]))
            .statement_to_then(Statement::Return(Some(Expr::Int(1))))
            .build()
    }));

    for (out_info, out_expr) in main.meta.outputs.iter().zip(out_exprs).rev() {
        if insert_test_outputs {
            main_block
                .stmts
                .push(call_stmt("test_output", [addr(out_expr.clone())]));
        }

        if let Some((rank, elem_info)) = match out_info {
            ValueInfo::Scalar(_) => Some((0, out_info)),
            ValueInfo::Array(array_info) => Some((
                array_info.sym_shape().unwrap().len(),
                array_info.element_type(),
            )),
            _ => None,
        } && let Some(print_fn) = match elem_info {
            ValueInfo::Scalar(types::ScalarInfo::Bool(_)) => Some("print_arr_bool"),
            ValueInfo::Scalar(types::ScalarInfo::Int(..)) => Some("print_arr_int"),
            ValueInfo::Scalar(types::ScalarInfo::Float(_)) => Some("print_arr_float"),
            ValueInfo::Scalar(types::ScalarInfo::Char(_)) => Some("print_arr_char"),
            _ => None,
        } {
            main_block.stmts.push(call_stmt(
                print_fn,
                if rank == 0 {
                    [addr(out_expr.clone()), Expr::new_null(), Expr::UInt(0)]
                } else {
                    [
                        arrow(dot(out_expr.clone(), "ptr"), "data"),
                        dot(out_expr.clone(), "dims"),
                        Expr::UInt(rank as u64),
                    ]
                },
            ));
        } else {
            let s = format!("[ {} ]\n", out_info.type_name());
            main_block.stmts.push(call_stmt(
                "printf",
                [Expr::new_str_lit(EncodingPrefix::None, &s)],
            ));
        }
        if let Some(destr) = type_cache.mk(out_info, &mut scope).destructor {
            main_block
                .stmts
                .push(call_stmt(destr, [out_expr, Expr::UInt(1)]));
        }
    }

    if insert_test_outputs {
        main_block.stmts.push(call_stmt("test_finish", []));
    }

    scope.global_stmts.push(GlobalStatement::Function(
        Function::new("main".to_owned(), Type::base(BaseType::Int))
            .body(main_block)
            .statement(Statement::Return(Some(Expr::Int(0))))
            .build(),
    ));

    scope
}

#[derive(Clone)]
struct TypeCacheEntry {
    name: Rc<str>,
    typ: Type,
    destructor: Option<String>,
    retain: Option<String>,
    inners: Vec<Rc<str>>,
}

struct TypeCache {
    map: HashMap<Rc<str>, TypeCacheEntry>,
}

impl TypeCache {
    fn new() -> Self {
        let map = [
            ("bool", BaseType::Bool),
            ("int", BaseType::Int64),
            ("float", BaseType::Double),
            ("char", BaseType::UInt32),
        ]
        .into_iter()
        .map(|(k, v)| {
            (
                k.into(),
                TypeCacheEntry {
                    name: k.into(),
                    typ: Type::base(v),
                    destructor: None,
                    retain: None,
                    inners: Vec::new(),
                },
            )
        })
        .collect();
        Self { map }
    }

    fn mk(&mut self, value_info: &ValueInfo, scope: &mut Scope) -> TypeCacheEntry {
        match value_info {
            ValueInfo::Scalar(scalar_info) => {
                let name = match scalar_info {
                    types::ScalarInfo::Bool(_) => "bool",
                    types::ScalarInfo::Int(..) => "int",
                    types::ScalarInfo::Float(_) => "float",
                    types::ScalarInfo::Char(_) => "char",
                };
                self.map[name].clone()
            }
            ValueInfo::Array(array_info) => {
                let rank = array_info.sym_shape().unwrap().len();
                let elem_entry = self.mk(array_info.element_type(), scope);

                let type_name = format!("arr{rank}_{}", elem_entry.name);
                if let Some(entry) = self.map.get(&*type_name) {
                    return entry.clone();
                }

                let inner_type_name = format!("data_{}", elem_entry.name);
                let inner_type_name_rc: Rc<str> = inner_type_name.clone().into();
                let inner_entry = self
                    .map
                    .entry(inner_type_name_rc.clone())
                    .or_insert_with(|| {
                        let struc = Struct::new(inner_type_name)
                            .field(Field::new("rc".to_owned(), Type::raw("atomic_size_t")).build())
                            .field(
                                Field::new(
                                    "data".to_owned(),
                                    Type::array(elem_entry.typ.clone(), None),
                                )
                                .build(),
                            )
                            .build();
                        scope
                            .global_stmts
                            .push(GlobalStatement::Struct(struc.clone()));
                        TypeCacheEntry {
                            name: inner_type_name_rc.clone(),
                            typ: struc.to_type(),
                            destructor: None,
                            retain: None,
                            inners: vec![elem_entry.name.clone()],
                        }
                    });

                let struc = Struct::new(type_name.clone())
                    .field(
                        Field::new(
                            "ptr".to_owned(),
                            Type::ptr(make_const(inner_entry.typ.clone())),
                        )
                        .build(),
                    )
                    .field(
                        Field::new(
                            "dims".to_owned(),
                            Type::array(size_t(), Some(Expr::UInt(rank as u64))),
                        )
                        .build(),
                    )
                    .build();
                scope
                    .global_stmts
                    .push(GlobalStatement::Struct(struc.clone()));

                let rc_ptr_expr = addr(arrow(dot(ident("arr"), "ptr"), "rc"));
                let rc_immortal_expr = eq(
                    call(
                        "atomic_load_explicit",
                        [rc_ptr_expr, ident("memory_order_relaxed")],
                    ),
                    ident("RC_IMMORTAL"),
                );
                let rc_immortal_check = Statement::If(
                    IfBuilder::new_with_then(
                        rc_immortal_expr,
                        Block::new().statement(Statement::Return(None)).build(),
                    )
                    .build(),
                );
                let mut_ptr_typ = Type::ptr(inner_entry.typ.clone());
                let ptr_stmt = Statement::Variable(
                    VariableBuilder::new_with_str("ptr", mut_ptr_typ.clone())
                        .value(cast(mut_ptr_typ, dot(ident("arr"), "ptr")))
                        .build(),
                );
                let mut_ptr_expr = ident("ptr");

                let destructor_name = format!("{type_name}__drop");
                let typ = struc.to_type();

                let destructor = Function::new(destructor_name.clone(), Type::base(BaseType::Void))
                    .param(ParameterBuilder::new_with_str("arr", typ.clone()).build())
                    .param(ParameterBuilder::new_with_str("n", size_t()).build())
                    .body({
                        let n_expr = ident("n");
                        let old_rc_stmt = Statement::Variable(
                            VariableBuilder::new_with_str(
                                "old_rc",
                                TypeBuilder::new(BaseType::Size).make_const().build(),
                            )
                            .value(call(
                                "atomic_fetch_sub_explicit",
                                [
                                    addr(arrow(mut_ptr_expr.clone(), "rc")),
                                    n_expr.clone(),
                                    ident("memory_order_acq_rel"),
                                ],
                            ))
                            .build(),
                        );

                        let cond = Expr::new_binary(ident("old_rc"), BinOp::LTE, n_expr.clone());
                        let arr_expr = ident("arr");
                        let mut then_block = Block::new().build();
                        if let Some(elem_destr) = elem_entry.destructor {
                            let len_expr = ident("len");
                            then_block.stmts.push(Statement::Variable(
                                VariableBuilder::new_with_str("len", size_t())
                                    .value(call(
                                        "elem_count",
                                        vec![
                                            dot(arr_expr.clone(), "dims"),
                                            Expr::UInt(rank as u64),
                                        ],
                                    ))
                                    .build(),
                            ));
                            then_block.stmts.push(counting_for(len_expr, |i_expr| {
                                call_stmt(
                                    elem_destr,
                                    [
                                        index(arrow(mut_ptr_expr.clone(), "data"), i_expr),
                                        Expr::UInt(1),
                                    ],
                                )
                            }));
                        }
                        then_block
                            .stmts
                            .push(call_stmt("free", [mut_ptr_expr.clone()]));
                        Block::new()
                            .statement(rc_immortal_check.clone())
                            .statement(ptr_stmt.clone())
                            .statement(old_rc_stmt)
                            .statement(Statement::If(
                                IfBuilder::new_with_then(cond, then_block).build(),
                            ))
                            .build()
                    })
                    .build();

                let retain_name = format!("{type_name}__retain");
                let retain = Function::new(retain_name.clone(), Type::base(BaseType::Void))
                    .param(ParameterBuilder::new_with_str("arr", typ.clone()).build())
                    .param(ParameterBuilder::new_with_str("n", size_t()).build())
                    .body({
                        let rc_incr_stmt = call_stmt(
                            "atomic_fetch_add_explicit",
                            [
                                addr(arrow(mut_ptr_expr, "rc")),
                                ident("n"),
                                ident("memory_order_relaxed"),
                            ],
                        );
                        Block::new()
                            .statement(rc_immortal_check)
                            .statement(ptr_stmt)
                            .statement(rc_incr_stmt)
                            .build()
                    })
                    .build();

                scope
                    .global_stmts
                    .push(GlobalStatement::Function(destructor));
                scope.global_stmts.push(GlobalStatement::Function(retain));

                let type_name: Rc<str> = type_name.into();
                let entry = TypeCacheEntry {
                    name: type_name.clone(),
                    typ,
                    destructor: Some(destructor_name),
                    retain: Some(retain_name),
                    inners: vec![inner_type_name_rc],
                };
                self.map.insert(type_name, entry.clone());

                entry
            }
            ValueInfo::Map(_) => todo!(),
            ValueInfo::Struct(_) => todo!(),
            ValueInfo::Enum(_) => todo!(),
        }
    }

    fn get(&self, name: &str) -> TypeCacheEntry {
        self.map[name].clone()
    }
}

fn translate_function(tir_func: &tir::Function, ctx: &mut CompileContext) -> (Vec<Expr>, Expr) {
    let mut owned_vals = tir_func
        .meta
        .inputs
        .iter()
        .enumerate()
        .map(|(i, info)| (format!("val0_{i}"), (info, 1)))
        .collect::<HashMap<String, (&ValueInfo, u64)>>();

    let exception_type = Type::raw("struct uiua_exception");
    let return_status_expr = var(
        "return_status",
        Type::ptr(exception_type.clone()),
        Some(Expr::new_null()),
        ctx.block,
    );

    let mut output_exprs = Vec::new();

    thread_local! {
        static EXCEPTION_LABEL_I: std::cell::Cell<usize> = 0.into();
    }
    let exception_label_i = EXCEPTION_LABEL_I.get();
    let exception_label = format!("exception_{exception_label_i}");
    EXCEPTION_LABEL_I.set(exception_label_i + 1);

    for node_idx in tir_func.graph.node_indices() {
        if !matches!(tir_func.graph[node_idx], Node::Input | Node::Output) {
            ctx.block
                .stmts
                .push(node_comment(ctx.tir, tir_func, node_idx));
        }
        if tir_func.graph.neighbors(node_idx).count() == 1
            && tir_func.node_metas[&node_idx].len() == 1
            && let Some(scalar_func) = impls::pervasive_monadic::get_scalar_func(
                node_idx,
                tir_func,
                ctx.type_cache,
                ctx.scope,
            )
        {
            let dep_edge = tir_func.graph.edges(node_idx).next().unwrap();
            let dep_node = dep_edge.target().index();
            let dep_idx = dep_edge.weight().0;
            let in_info = &tir_func.node_metas[&dep_edge.target()][dep_idx];
            let out_info = &tir_func.node_metas[&node_idx][0];

            let old_ident = format!("val{dep_node}_{dep_idx}");
            let in_expr = ident(&old_ident);
            let new_ident = format!("val{}_0", node_idx.index());

            impls::pervasive_monadic::pervasive_monadic_new_alloc_impl(
                scalar_func,
                new_ident.clone(),
                in_expr.clone(),
                in_info,
                out_info,
                ctx,
            );

            ctx.invk_destr(in_expr, in_info, 1);
            deown_value(old_ident, &mut owned_vals);
            owned_vals.insert(new_ident, (out_info, 1));
        } else if let Some(func) = impls::array_monadic::get_impl(&tir_func.graph[node_idx]) {
            let dep_edge = tir_func.graph.edges(node_idx).next().unwrap();
            let dep_node = dep_edge.target().index();
            let dep_idx = dep_edge.weight().0;
            let in_info = &tir_func.node_metas[&dep_edge.target()][dep_idx];
            let out_info = &tir_func.node_metas[&node_idx][0];

            let old_ident = format!("val{dep_node}_{dep_idx}");
            let in_expr = ident(old_ident.clone());
            let new_ident = format!("val{}_0", node_idx.index());
            let out_expr = var(new_ident.clone(), ctx.tmk(out_info).typ, None, ctx.block);

            let mut block = Block::new().build();

            func(
                in_info,
                in_expr.clone(),
                out_info,
                out_expr,
                &mut ctx.with_block(&mut block),
                ExceptionContext {
                    return_status_expr: &return_status_expr,
                    exception_label: &exception_label,
                    owned_vals: &owned_vals,
                    span_i: tir_func.spans[&node_idx],
                },
            );

            ctx.block.stmts.push(Statement::Block(block));

            ctx.invk_destr(in_expr, in_info, 1);
            deown_value(old_ident, &mut owned_vals);
            owned_vals.insert(new_ident, (out_info, 1));
        } else {
            let node = &tir_func.graph[node_idx];
            match node {
                Node::Input => {}
                Node::Output => {
                    for dep_edge in tir_func
                        .graph
                        .edges(node_idx)
                        .sorted_by_key(|e| e.weight().1)
                    {
                        let val_name =
                            format!("val{}_{}", dep_edge.target().index(), dep_edge.weight().0);
                        deown_value(&val_name, &mut owned_vals);
                        output_exprs.push(ident(val_name));
                    }
                }
                Node::Constant(value_info) => {
                    let name = format!("val{}_0", node_idx.index());
                    var(
                        &name,
                        ctx.tmk(value_info).typ,
                        Some(constant(value_info, ctx.type_cache, ctx.scope)),
                        ctx.block,
                    );
                    owned_vals.insert(name, (value_info, 1));
                }
                Node::FuncPrim(_) => todo!(),
                Node::TirOp(_) => todo!(),
                Node::ModPrim(tir::Prim::Prim(uiua::Primitive::Rows), funcs) => {
                    let func = &funcs[0];
                    let (in_infos, in_exprs): (Vec<_>, Vec<_>) = tir_func
                        .graph
                        .edges(node_idx)
                        .sorted_by_key(|e| e.weight().1)
                        .map(|e| {
                            let dep_idx = e.target();
                            let out_i = e.weight().0;
                            (
                                &tir_func.node_metas[&dep_idx][out_i],
                                ident(format!("val{}_{out_i}", dep_idx.index())),
                            )
                        })
                        .unzip();
                    let out_infos = &tir_func.node_metas[&node_idx];
                    let out_exprs = (0..func.meta.outputs.len())
                        .into_iter()
                        .map(|out_i| {
                            var(
                                format!("val{}_{out_i}", node_idx.index()),
                                ctx.tmk(&out_infos[out_i]).typ,
                                None,
                                ctx.block,
                            )
                        })
                        .collect_vec();
                    impls::mapping_mod::rows(
                        func,
                        in_infos,
                        in_exprs,
                        out_infos,
                        out_exprs,
                        ctx,
                        ExceptionContext {
                            return_status_expr: &return_status_expr,
                            exception_label: &exception_label,
                            owned_vals: &owned_vals,
                            span_i: tir_func.spans[&node_idx],
                        },
                    );
                }
                Node::ModPrim(..) => todo!(),
                Node::Call(binding_idx) => {
                    let func_name = format!("func{binding_idx}");
                    let called_func = &ctx.tir.bindings[*binding_idx].func;
                    let mut params = tir_func
                        .graph
                        .edges(node_idx)
                        .sorted_by_key(|e| e.weight().1)
                        .map(|e| format!("val{}_{}", e.target().index(), e.weight().0))
                        .inspect(|ident| deown_value(ident, &mut owned_vals))
                        .map(ident)
                        .collect_vec();
                    let new_var_names = (0..called_func.meta.outputs.len())
                        .into_iter()
                        .map(|out_i| format!("val{}_{out_i}", node_idx.index()))
                        .collect_vec();
                    params.extend(called_func.meta.outputs.iter().zip(&new_var_names).map(
                        |(out_info, var_name)| {
                            let typ = ctx.tmk(out_info).typ;
                            let var = var(var_name, typ, None, ctx.block);
                            addr(var)
                        },
                    ));
                    let call_return_status_expr = var(
                        format!("return_status{}", node_idx.index()),
                        Type::ptr(exception_type.clone()),
                        Some(call(func_name, params)),
                        ctx.block,
                    );
                    let exception_if = IfBuilder::new_with_then(call_return_status_expr.clone(), {
                        let mut exception_block = Block::new().build();
                        exception_block
                            .stmts
                            .push(assign(return_status_expr.clone(), call_return_status_expr));
                        ctx.with_block(&mut exception_block)
                            .invk_destrs(&owned_vals);
                        exception_block
                            .stmts
                            .push(Statement::GoTo(exception_label.clone()));
                        exception_block
                    })
                    .build();
                    ctx.block.stmts.push(Statement::If(exception_if));
                    for (out_info, var_name) in called_func.meta.outputs.iter().zip(new_var_names) {
                        owned_vals.insert(var_name, (out_info, 1));
                    }
                }
            }
        }

        let mut usage_counts = vec![0; tir_func.node_metas[&node_idx].len()];
        for edge in tir_func
            .graph
            .edges_directed(node_idx, petgraph::Direction::Incoming)
        {
            let out_i = edge.weight().0;
            usage_counts[out_i] += 1;
        }
        for (out_i, usage_count) in usage_counts.into_iter().enumerate() {
            if usage_count == 1 {
                continue;
            }
            let out_info = &tir_func.node_metas[&node_idx][out_i];
            let entry = ctx.tmk(out_info);
            let out_name = format!("val{}_{out_i}", node_idx.index());
            if let Some((f, n)) = if usage_count == 0 {
                deown_value(&out_name, &mut owned_vals);
                entry.destructor.map(|destr| (destr, 1))
            } else {
                owned_vals.get_mut(&out_name).unwrap().1 += usage_count - 1;
                entry.retain.map(|retain| (retain, usage_count - 1))
            } {
                ctx.block
                    .stmts
                    .push(call_stmt(f, [ident(out_name), Expr::UInt(n)]));
            }
        }
    }

    assert_eq!(
        owned_vals.len(),
        0,
        "All values should be dropped or returned by now."
    );

    ctx.block.stmts.push(Statement::Label(exception_label));

    (output_exprs, return_status_expr)
}

fn translate_binding(binding_idx: usize, tir: &Tir, scope: &mut Scope, type_cache: &mut TypeCache) {
    let binding = &tir.bindings[binding_idx];

    let mut block = Block::new().build();

    let return_type = Type::ptr(Type::raw("struct uiua_exception"));

    let (out_exprs, return_status_expr) = translate_function(
        &binding.func,
        &mut CompileContext {
            block: &mut block,
            scope,
            type_cache,
            tir,
        },
    );

    let mut return_block = Block::new().build();
    for (out_i, out_expr) in out_exprs.into_iter().enumerate() {
        return_block.stmts.push(assign(
            Expr::new_unary(ident(format!("out{out_i}")), UnaryOp::Deref),
            out_expr,
        ));
    }
    block.stmts.push(Statement::If(
        IfBuilder::new_with_then(
            Expr::new_unary(return_status_expr.clone(), UnaryOp::LogicNeg),
            return_block,
        )
        .build(),
    ));

    block
        .stmts
        .push(Statement::Return(Some(return_status_expr)));

    let mut params = binding
        .func
        .meta
        .inputs
        .iter()
        .map(|input_info| type_cache.mk(input_info, scope).typ)
        .enumerate()
        .map(|(i, typ)| ParameterBuilder::new(format!("val0_{i}"), typ).build())
        .collect_vec();
    params.extend(
        binding
            .func
            .meta
            .outputs
            .iter()
            .map(|output_info| Type::ptr(type_cache.mk(output_info, scope).typ))
            .enumerate()
            .map(|(i, typ)| ParameterBuilder::new(format!("out{i}"), typ).build()),
    );
    let func = Function::new(format!("func{binding_idx}"), return_type)
        .params(params)
        .body(block)
        .doc(DocComment::new().line(binding.func_id.to_string()).build())
        .build();

    scope.global_stmts.push(GlobalStatement::Function(func));
}

fn deown_value(name: impl AsRef<str>, owned_vals: &mut HashMap<String, (&ValueInfo, u64)>) {
    let name = name.as_ref();
    if let Some((_, n)) = owned_vals.get_mut(name) {
        *n -= 1;
        if *n == 0 {
            owned_vals.remove(name);
        }
    }
}

fn node_comment(
    tir: &Tir,
    func: &tir::Function,
    node_idx: petgraph::stable_graph::NodeIndex,
) -> Statement {
    let desc = match &func.graph[node_idx] {
        // Debug output for constant arrays is long and largely redundant. Just read the span.
        Node::Constant(_) => "constant".to_owned(),
        node => format!("{node:}"),
    };

    let mut source = String::new();
    if let Some(&i) = func.spans.get(&node_idx)
        && let uiua::Span::Code(span) = &tir.spans[i]
        && let Some(text) = match &span.src {
            uiua::InputSrc::File(path) => tir.files.get(&**path),
            uiua::InputSrc::Str(i) => tir.string_inputs.get(*i),
            _ => None,
        }
        && let Some(snippet) = text.get(span.start.byte_pos as usize..span.end.byte_pos as usize)
    {
        let snippet = snippet.replace('\n', " ");
        source = format!("{}:{}: `{snippet}` ", span.start.line, span.start.col);
    }

    let comment = format!("{source}{desc}");
    Statement::Comment(CommentBuilder::new_with_str(&comment).build())
}
