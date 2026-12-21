#![expect(clippy::too_many_lines, reason = "Codegen is very verbose")]
#![expect(clippy::similar_names)]

use itertools::Itertools;
use petgraph::visit::EdgeRef;
use std::collections::HashMap;
use std::rc::Rc;
use tamago::{
    AssignOp, BaseType, BinOp, Block, DocComment, EncodingPrefix, Expr, Field, ForBuilder,
    Function, GlobalStatement, IfBuilder, IncludeBuilder, Macro, ObjMacro, ParameterBuilder, Scope,
    Statement, Struct, Type, TypeBuilder, UnaryOp, VariableBuilder,
};

use crate::tir::{self, Node, Tir, ValueInfo, types};

mod impls;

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
}

pub fn tir_to_c(tir: &Tir) -> Scope {
    let mut type_cache = TypeCache::new();

    let mut scope = Scope::new()
        .global_statements(
            [
                "uiua_runtime.h",
                "stdlib.h",
                "stdint.h",
                "stdbool.h",
                "stdatomic.h",
                "stdio.h",
                "string.h",
                "math.h",
                "inttypes.h",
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
    for (out_info, out_expr) in main.meta.outputs.iter().zip(out_exprs).rev() {
        if let ValueInfo::Array(array_info) = out_info
            && let Some(print_fn) = match array_info.element_type() {
                ValueInfo::Scalar(types::ScalarInfo::Bool(_)) => Some("print_arr_bool"),
                ValueInfo::Scalar(types::ScalarInfo::Int(..)) => Some("print_arr_i64"),
                ValueInfo::Scalar(types::ScalarInfo::Float(_)) => Some("print_arr_f64"),
                _ => None,
            }
        {
            let rank = array_info.sym_shape().unwrap().len();
            main_block
                .stmts
                .push(Statement::Expr(Expr::new_fn_call_with_name(
                    print_fn.to_owned(),
                    vec![
                        Expr::new_ptr_mem_access_with_str(
                            Expr::new_mem_access_with_str(out_expr.clone(), "ptr"),
                            "data",
                        ),
                        Expr::new_mem_access_with_str(out_expr.clone(), "dims"),
                        Expr::UInt(rank as u64),
                    ],
                )));
        } else if let ValueInfo::Scalar(scalar_info) = out_info
            && let Some(fmt_s) = match scalar_info {
                types::ScalarInfo::Bool(_) => Some("%d\n"),
                types::ScalarInfo::Int(_, _) => Some("%lld\n"),
                types::ScalarInfo::Float(_) => Some("%f\n"),
                types::ScalarInfo::Char(_) => None,
            }
        {
            main_block
                .stmts
                .push(Statement::Expr(Expr::new_fn_call_with_name(
                    "printf".to_owned(),
                    vec![
                        Expr::new_str_lit(EncodingPrefix::None, fmt_s),
                        out_expr.clone(),
                    ],
                )));
        } else {
            let s = format!("[ {} ]\n", out_info.type_name());
            main_block
                .stmts
                .push(Statement::Expr(Expr::new_fn_call_with_name(
                    "printf".to_owned(),
                    vec![Expr::new_str_lit(EncodingPrefix::None, &s)],
                )));
        }
        if let Some(destr) = type_cache.mk(out_info, &mut scope).destructor {
            main_block
                .stmts
                .push(Statement::Expr(Expr::new_fn_call_with_name(
                    destr,
                    vec![out_expr, Expr::UInt(1)],
                )));
        }
    }

    scope.global_stmts.push(GlobalStatement::Function(
        Function::new("main".to_owned(), Type::base(BaseType::Int))
            .body(main_block)
            .statement(Statement::Return(Some(Expr::Int(0))))
            .build(),
    ));

    scope
}

fn make_const(ty: Type) -> Type {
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
                    types::ScalarInfo::Int(_, _) => "int",
                    types::ScalarInfo::Float(_) => "float",
                    types::ScalarInfo::Char(_) => "char",
                };
                self.map[name].clone()
            }
            ValueInfo::Array(array_info) => {
                let rank = array_info
                    .sym_shape()
                    .expect("Unranked array raeched codegen stage")
                    .len();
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
                            Type::array(Type::base(BaseType::Size), Some(Expr::UInt(rank as u64))),
                        )
                        .build(),
                    )
                    .build();
                scope
                    .global_stmts
                    .push(GlobalStatement::Struct(struc.clone()));

                let rc_ptr_expr = Expr::new_unary(
                    Expr::new_ptr_mem_access_with_str(
                        Expr::new_mem_access_with_str(Expr::new_ident_with_str("arr"), "ptr"),
                        "rc",
                    ),
                    UnaryOp::AddrOf,
                );
                let rc_immortal_expr = Expr::new_binary(
                    Expr::new_fn_call_with_name(
                        "atomic_load_explicit".to_owned(),
                        vec![
                            rc_ptr_expr,
                            Expr::new_ident_with_str("memory_order_relaxed"),
                        ],
                    ),
                    BinOp::Eq,
                    Expr::new_ident_with_str("RC_IMMORTAL"),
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
                        .value(Expr::new_cast(
                            mut_ptr_typ,
                            Expr::new_mem_access_with_str(Expr::new_ident_with_str("arr"), "ptr"),
                        ))
                        .build(),
                );
                let mut_ptr_expr = Expr::new_ident_with_str("ptr");

                let destructor_name = format!("{type_name}__drop");
                let typ = struc.to_type();

                let destructor = Function::new(destructor_name.clone(), Type::base(BaseType::Void))
                    .param(ParameterBuilder::new_with_str("arr", typ.clone()).build())
                    .param(ParameterBuilder::new_with_str("n", Type::base(BaseType::Size)).build())
                    .body({
                        let n_expr = Expr::new_ident_with_str("n");
                        let old_rc_stmt = Statement::Variable(
                            VariableBuilder::new_with_str(
                                "old_rc",
                                TypeBuilder::new(BaseType::Size).make_const().build(),
                            )
                            .value(Expr::new_fn_call_with_name(
                                "atomic_fetch_sub_explicit".to_owned(),
                                vec![
                                    Expr::new_unary(
                                        Expr::new_ptr_mem_access_with_str(
                                            mut_ptr_expr.clone(),
                                            "rc",
                                        ),
                                        UnaryOp::AddrOf,
                                    ),
                                    n_expr.clone(),
                                    Expr::new_ident_with_str("memory_order_acq_rel"),
                                ],
                            ))
                            .build(),
                        );

                        let cond = Expr::new_binary(
                            Expr::new_ident_with_str("old_rc"),
                            BinOp::LTE,
                            n_expr.clone(),
                        );
                        let arr_expr = Expr::new_ident_with_str("arr");
                        let mut then_block = Block::new();
                        if let Some(elem_destr) = elem_entry.destructor {
                            let i_expr = Expr::new_ident_with_str("i");
                            let len_expr = Expr::new_ident_with_str("len");
                            then_block = then_block.statement(Statement::Variable(
                                VariableBuilder::new_with_str("len", Type::base(BaseType::Size))
                                    .value(Expr::new_fn_call_with_name(
                                        "elem_count".to_owned(),
                                        vec![
                                            Expr::new_mem_access_with_str(arr_expr.clone(), "dims"),
                                            Expr::UInt(rank as u64),
                                        ],
                                    ))
                                    .build(),
                            ));
                            then_block = then_block.statement(Statement::For(
                                ForBuilder::new()
                                    .init_decl(
                                        VariableBuilder::new_with_str(
                                            "i",
                                            Type::base(BaseType::Size),
                                        )
                                        .value(Expr::UInt(0))
                                        .build(),
                                    )
                                    .cond(Expr::new_binary(i_expr.clone(), BinOp::LT, len_expr))
                                    .step(Expr::new_unary(i_expr.clone(), UnaryOp::Inc))
                                    .statement(Statement::Expr(Expr::new_fn_call_with_name(
                                        elem_destr,
                                        vec![
                                            Expr::new_arr_index(
                                                Expr::new_ptr_mem_access_with_str(
                                                    mut_ptr_expr.clone(),
                                                    "data",
                                                ),
                                                i_expr,
                                            ),
                                            n_expr,
                                        ],
                                    )))
                                    .build(),
                            ));
                        }
                        then_block =
                            then_block.statement(Statement::Expr(Expr::new_fn_call_with_name(
                                "free".to_owned(),
                                vec![mut_ptr_expr.clone()],
                            )));
                        Block::new()
                            .statement(rc_immortal_check.clone())
                            .statement(ptr_stmt.clone())
                            .statement(old_rc_stmt)
                            .statement(Statement::If(
                                IfBuilder::new_with_then(cond, then_block.build()).build(),
                            ))
                            .build()
                    })
                    .build();

                let retain_name = format!("{type_name}__retain");
                let retain = Function::new(retain_name.clone(), Type::base(BaseType::Void))
                    .param(ParameterBuilder::new_with_str("arr", typ.clone()).build())
                    .param(ParameterBuilder::new_with_str("n", Type::base(BaseType::Size)).build())
                    .body({
                        let rc_incr_stmt = Statement::Expr(Expr::new_fn_call_with_name(
                            "atomic_fetch_add_explicit".to_owned(),
                            vec![
                                Expr::new_unary(
                                    Expr::new_ptr_mem_access_with_str(mut_ptr_expr, "rc"),
                                    UnaryOp::AddrOf,
                                ),
                                Expr::new_ident_with_str("n"),
                                Expr::new_ident_with_str("memory_order_relaxed"),
                            ],
                        ));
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

fn constant(value: &ValueInfo, type_cache: &mut TypeCache, scope: &mut Scope) -> Expr {
    let typ = type_cache.mk(value, scope);

    match value {
        ValueInfo::Scalar(scalar) => match *scalar {
            types::ScalarInfo::Bool(Some(b)) => Expr::Bool(b),
            types::ScalarInfo::Int(Some(i), _) => Expr::Int(i),
            types::ScalarInfo::Float(Some(f)) => Expr::Double(f),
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
                    Expr::new_ident_with_str("RC_IMMORTAL"),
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

            Expr::new_init_struct_designated(
                ["ptr", "dims"].map(str::to_owned).to_vec(),
                vec![
                    Expr::new_unary(Expr::new_ident(data_name), UnaryOp::AddrOf),
                    Expr::new_init_arr_in_order(
                        shape.iter().map(|dim| Expr::UInt(*dim as u64)).collect(),
                    ),
                ],
            )
        }
        ValueInfo::Map(_) => todo!(),
        ValueInfo::Struct(_) => todo!(),
        ValueInfo::Enum(_) => todo!(),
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
    // TODO: Actually do stuff with this
    let return_status_expr = mk_var(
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
        if tir_func.graph.neighbors(node_idx).count() == 1
            && tir_func.node_metas[&node_idx].len() == 1
            && let Some(scalar_func) =
                impls::pervasive_monadic(node_idx, tir_func, ctx.type_cache, ctx.scope)
        {
            let dep_edge = tir_func.graph.edges(node_idx).next().unwrap();
            let dep_node = dep_edge.target().index();
            let dep_idx = dep_edge.weight().0;
            let in_info = &tir_func.node_metas[&dep_edge.target()][0];
            let out_info = &tir_func.node_metas[&node_idx][0];

            let old_ident = format!("val{dep_node}_{dep_idx}");
            let in_expr = Expr::new_ident_with_str(&old_ident);
            let new_ident = format!("val{}_0", node_idx.index());

            pervasive_monadic_new_alloc(
                scalar_func,
                new_ident.clone(),
                in_expr.clone(),
                in_info,
                out_info,
                ctx,
            );

            if let Some(destr) = ctx.type_cache.mk(in_info, ctx.scope).destructor {
                ctx.block
                    .stmts
                    .push(Statement::Expr(Expr::new_fn_call_with_name(
                        destr,
                        vec![in_expr, Expr::UInt(1)],
                    )));
            }

            if let Some((_, n)) = owned_vals.get_mut(&old_ident) {
                *n -= 1;
                if *n == 0 {
                    owned_vals.remove(&old_ident);
                }
            }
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

                        if let Some((_, n)) = owned_vals.get_mut(&val_name) {
                            *n -= 1;
                            if *n == 0 {
                                owned_vals.remove(&val_name);
                            }
                        }

                        output_exprs.push(Expr::new_ident(val_name));
                    }
                }
                Node::Constant(value_info) => {
                    ctx.block.stmts.push(Statement::Variable(
                        VariableBuilder::new(
                            format!("val{}_0", node_idx.index()),
                            ctx.type_cache.mk(value_info, ctx.scope).typ,
                        )
                        .value(constant(value_info, ctx.type_cache, ctx.scope))
                        .build(),
                    ));
                }
                Node::FuncPrim(tir::Prim::Prim(uiua::Primitive::Range)) => {
                    let dep_edge = tir_func.graph.edges(node_idx).next().unwrap();
                    let dep_node = dep_edge.target().index();
                    let dep_idx = dep_edge.weight().0;
                    let in_info = &tir_func.node_metas[&dep_edge.target()][0];
                    let out_info = &tir_func.node_metas[&node_idx][0];
                    let in_entry = ctx.type_cache.mk(in_info, ctx.scope);
                    let out_entry = ctx.type_cache.mk(out_info, ctx.scope);

                    let old_ident = format!("val{dep_node}_{dep_idx}");
                    let in_expr = Expr::new_ident(old_ident);
                    let new_ident = format!("val{}_0", node_idx.index());

                    match in_info {
                        ValueInfo::Scalar(scalar_info) => match scalar_info {
                            types::ScalarInfo::Bool(_) => todo!(),
                            types::ScalarInfo::Int(_, _) => {
                                let int = in_entry.typ;
                                let mut block = Block::new().build();
                                let mag_expr = mk_var(
                                    "mag",
                                    int.clone(),
                                    Some(Expr::new_cast(
                                        Type::base(BaseType::Size),
                                        Expr::new_fn_call_with_name(
                                            "imaxabs".to_owned(),
                                            vec![in_expr.clone()],
                                        ),
                                    )),
                                    &mut block,
                                );
                                let neg_expr = mk_var(
                                    "neg",
                                    Type::base(BaseType::Bool),
                                    Some(Expr::new_binary(in_expr, BinOp::LT, Expr::Int(0))),
                                    &mut block,
                                );
                                let inner_type = ctx.type_cache.get(&out_entry.inners[0]).typ;
                                let ptr_expr = mk_var(
                                    "ptr",
                                    Type::ptr(inner_type.clone()),
                                    Some(mk_malloc(Expr::new_binary(
                                        Expr::new_sizeof(inner_type),
                                        BinOp::Add,
                                        Expr::new_binary(
                                            Expr::new_sizeof(int.clone()),
                                            BinOp::Mul,
                                            mag_expr.clone(),
                                        ),
                                    ))),
                                    &mut block,
                                );
                                let i_expr = Expr::new_ident_with_str("i");
                                block.stmts.push(Statement::For(
                                    ForBuilder::new()
                                        .init_decl(
                                            VariableBuilder::new_with_str(
                                                "i",
                                                Type::base(BaseType::Size),
                                            )
                                            .value(Expr::Int(0))
                                            .build(),
                                        )
                                        .cond(Expr::new_binary(
                                            i_expr.clone(),
                                            BinOp::LT,
                                            mag_expr.clone(),
                                        ))
                                        .step(Expr::new_unary(i_expr.clone(), UnaryOp::Inc))
                                        .body({
                                            let lhs_expr = Expr::new_arr_index(
                                                Expr::new_ptr_mem_access_with_str(
                                                    ptr_expr.clone(),
                                                    "data",
                                                ),
                                                i_expr.clone(),
                                            );
                                            let i_cast_expr = Expr::new_cast(int, i_expr);
                                            let assign_stmt = Statement::If(
                                                IfBuilder::new(neg_expr)
                                                    .then(
                                                        Block::new()
                                                            .statement(Statement::Expr(
                                                                Expr::new_assign(
                                                                    lhs_expr.clone(),
                                                                    AssignOp::Assign,
                                                                    Expr::new_binary(
                                                                        Expr::Int(-1),
                                                                        BinOp::Sub,
                                                                        i_cast_expr.clone(),
                                                                    ),
                                                                ),
                                                            ))
                                                            .build(),
                                                    )
                                                    .other(
                                                        Block::new()
                                                            .statement(Statement::Expr(
                                                                Expr::new_assign(
                                                                    lhs_expr,
                                                                    AssignOp::Assign,
                                                                    i_cast_expr,
                                                                ),
                                                            ))
                                                            .build(),
                                                    )
                                                    .build(),
                                            );
                                            Block::new().statement(assign_stmt).build()
                                        })
                                        .build(),
                                ));
                                let var_expr = mk_var(new_ident, out_entry.typ, None, ctx.block);
                                block.stmts.push(Statement::Expr(Expr::new_assign(
                                    Expr::new_mem_access_with_str(var_expr.clone(), "ptr"),
                                    AssignOp::Assign,
                                    ptr_expr,
                                )));
                                block.stmts.push(Statement::Expr(Expr::new_assign(
                                    Expr::new_arr_index(
                                        Expr::new_mem_access_with_str(var_expr.clone(), "dims"),
                                        Expr::UInt(0),
                                    ),
                                    AssignOp::Assign,
                                    mag_expr,
                                )));
                                ctx.block.stmts.push(Statement::Block(block));
                            }
                            _ => unreachable!(),
                        },
                        ValueInfo::Array(_) => todo!(),
                        _ => unreachable!(),
                    }
                }
                Node::FuncPrim(_) => todo!(),
                Node::TirOp(_) => todo!(),
                Node::ModPrim(..) => todo!(),
                Node::Call(binding_idx) => {
                    let func_name = format!("func{binding_idx}");
                    let called_func = &ctx.tir.bindings[*binding_idx].func;
                    let mut params = tir_func
                        .graph
                        .edges(node_idx)
                        .sorted_by_key(|e| e.weight().1)
                        .map(|e| format!("val{}_{}", e.target().index(), e.weight().0))
                        .map(Expr::new_ident)
                        .collect_vec();
                    params.extend(called_func.meta.outputs.iter().enumerate().map(
                        |(out_i, out_info)| {
                            let typ = ctx.type_cache.mk(out_info, ctx.scope).typ;
                            let var = mk_var(
                                format!("val{}_{out_i}", node_idx.index()),
                                typ,
                                None,
                                ctx.block,
                            );
                            Expr::new_unary(var, UnaryOp::AddrOf)
                        },
                    ));
                    ctx.block
                        .stmts
                        .push(Statement::Expr(Expr::new_fn_call_with_name(
                            func_name, params,
                        )));
                }
            }
        }

        let mut usage_counts = Vec::new();
        for edge in tir_func
            .graph
            .edges_directed(node_idx, petgraph::Direction::Incoming)
        {
            let out_i = edge.weight().0;
            if usage_counts.len() <= out_i {
                usage_counts.resize(out_i + 1, 0);
            }
            usage_counts[out_i] += 1;
        }
        for (out_i, usage_count) in usage_counts.into_iter().enumerate() {
            if usage_count == 1 {
                continue;
            }
            let out_info = &tir_func.node_metas[&node_idx][out_i];
            let entry = ctx.type_cache.mk(out_info, ctx.scope);
            if let Some((f, n)) = if usage_count == 0 {
                entry.destructor.map(|destr| (destr, 1))
            } else {
                entry.retain.map(|retain| (retain, usage_count - 1))
            } {
                ctx.block
                    .stmts
                    .push(Statement::Expr(Expr::new_fn_call_with_name(
                        f,
                        vec![
                            Expr::new_ident(format!("val{}_{out_i}", node_idx.index())),
                            Expr::UInt(n),
                        ],
                    )));
            }
        }
    }

    for (name, (info, owned_count)) in owned_vals {
        if let Some(destr) = ctx.type_cache.mk(info, ctx.scope).destructor {
            ctx.block
                .stmts
                .push(Statement::Expr(Expr::new_fn_call_with_name(
                    destr,
                    vec![Expr::new_ident(name), Expr::UInt(owned_count)],
                )));
        }
    }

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
    for (out_i, out_expr) in out_exprs.into_iter().enumerate() {
        block.stmts.push(Statement::Expr(Expr::new_assign(
            Expr::new_unary(Expr::new_ident(format!("out{out_i}")), UnaryOp::Deref),
            AssignOp::Assign,
            out_expr,
        )));
    }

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

fn pervasive_monadic_new_alloc(
    scalar_func: impl Fn(Expr) -> Expr,
    var_name: String,
    input_expr: Expr,
    input_info: &ValueInfo,
    output_info: &ValueInfo,
    ctx: &mut CompileContext,
) -> Expr {
    let in_entry = ctx.type_cache.mk(input_info, ctx.scope);
    let out_entry = ctx.type_cache.mk(output_info, ctx.scope);

    match input_info {
        ValueInfo::Scalar(_) => {
            ctx.block.stmts.push(Statement::Variable(
                VariableBuilder::new(var_name.clone(), out_entry.typ.clone())
                    .value(scalar_func(input_expr))
                    .build(),
            ));
            Expr::new_ident(var_name)
        }
        ValueInfo::Array(in_array_info) => {
            let ValueInfo::Array(out_array_info) = output_info else {
                unreachable!()
            };

            let mut block = Block::new().build();

            let input_expr = mk_var("input", in_entry.typ.clone(), Some(input_expr), &mut block);

            let rank = in_array_info
                .sym_shape()
                .expect("Unranked array reached codegen")
                .len();

            let len_expr = mk_elem_count(input_expr.clone(), rank, &mut block);

            let in_inner_entry = ctx.type_cache.get(&in_entry.inners[0]);
            let in_elem_entry = ctx.type_cache.get(&in_inner_entry.inners[0]);
            let out_inner_entry = ctx.type_cache.get(&out_entry.inners[0]);
            let out_elem_entry = ctx.type_cache.get(&out_inner_entry.inners[0]);

            let new_ptr_expr = mk_var(
                "new_ptr",
                Type::ptr(out_inner_entry.typ.clone()),
                Some(mk_malloc(Expr::new_binary(
                    Expr::new_sizeof(out_inner_entry.typ),
                    BinOp::Add,
                    Expr::new_binary(
                        Expr::new_sizeof(out_elem_entry.typ),
                        BinOp::Mul,
                        len_expr.clone(),
                    ),
                ))),
                &mut block,
            );

            block
                .stmts
                .push(Statement::Expr(Expr::new_fn_call_with_name(
                    "atomic_init".to_owned(),
                    vec![
                        Expr::new_unary(
                            Expr::new_ptr_mem_access_with_str(new_ptr_expr.clone(), "rc"),
                            UnaryOp::AddrOf,
                        ),
                        Expr::UInt(1),
                    ],
                )));

            let i_expr = Expr::new_ident_with_str("i");

            let mut for_block = Block::new().build();
            let elem_in_expr = mk_var(
                "elem_in",
                in_elem_entry.typ,
                Some(Expr::new_arr_index(
                    Expr::new_ptr_mem_access_with_str(
                        Expr::new_mem_access_with_str(input_expr.clone(), "ptr"),
                        "data",
                    ),
                    i_expr.clone(),
                )),
                &mut for_block,
            );
            let mut sub_ctx = ctx.with_block(&mut for_block);
            pervasive_monadic_new_alloc(
                scalar_func,
                "elem_out".to_owned(),
                elem_in_expr,
                in_array_info.element_type(),
                out_array_info.element_type(),
                &mut sub_ctx,
            );
            for_block.stmts.push(Statement::Expr(Expr::new_assign(
                Expr::new_arr_index(
                    Expr::new_ptr_mem_access_with_str(new_ptr_expr.clone(), "data"),
                    i_expr.clone(),
                ),
                AssignOp::Assign,
                Expr::new_ident_with_str("elem_out"),
            )));

            block.stmts.push(Statement::For(
                ForBuilder::new()
                    .init_decl(
                        VariableBuilder::new_with_str("i", Type::base(BaseType::Size))
                            .value(Expr::UInt(0))
                            .build(),
                    )
                    .cond(Expr::new_binary(i_expr.clone(), BinOp::LT, len_expr))
                    .step(Expr::new_unary(i_expr, UnaryOp::Inc))
                    .body(for_block)
                    .build(),
            ));

            let var_expr = mk_var(var_name, out_entry.typ, None, ctx.block);
            block.stmts.push(Statement::Expr(Expr::new_assign(
                Expr::new_mem_access_with_str(var_expr.clone(), "ptr"),
                AssignOp::Assign,
                new_ptr_expr,
            )));
            mk_memcpy(
                Expr::new_mem_access_with_str(var_expr.clone(), "dims"),
                Expr::new_mem_access_with_str(input_expr, "dims"),
                Expr::new_binary(
                    Expr::new_sizeof(Type::base(BaseType::Size)),
                    BinOp::Mul,
                    Expr::UInt(rank as u64),
                ),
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

fn mk_var(var_name: impl ToString, typ: Type, value: Option<Expr>, block: &mut Block) -> Expr {
    let var_name = var_name.to_string();
    let mut var = VariableBuilder::new(var_name.clone(), typ);
    if let Some(value) = value {
        var = var.value(value);
    }
    block.stmts.push(Statement::Variable(var.build()));
    Expr::new_ident(var_name)
}

fn mk_elem_count(arr: Expr, rank: usize, block: &mut Block) -> Expr {
    let expr = Expr::new_fn_call_with_name(
        "elem_count".to_owned(),
        vec![
            Expr::new_mem_access_with_str(arr, "dims"),
            Expr::UInt(rank as u64),
        ],
    );
    mk_var("len", Type::base(BaseType::Size), Some(expr), block)
}

fn mk_malloc(size: Expr) -> Expr {
    Expr::new_fn_call_with_name("malloc".to_owned(), vec![size])
}

fn mk_memcpy(dest: Expr, src: Expr, n: Expr, block: &mut Block) {
    block
        .stmts
        .push(Statement::Expr(Expr::new_fn_call_with_name(
            "memcpy".to_owned(),
            vec![dest, src, n],
        )));
}
