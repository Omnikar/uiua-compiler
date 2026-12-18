#![expect(clippy::too_many_lines, reason = "Codegen is very verbose")]

use std::collections::HashMap;
use std::rc::Rc;
use tamago::{
    AssignOp, BaseType, BinOp, Block, Expr, Field, ForBuilder, ForInit, Function, GlobalStatement,
    IfBuilder, IncludeBuilder, Macro, ObjMacro, ParameterBuilder, Scope, Statement, Struct, Type,
    TypeBuilder, UnaryOp, VariableBuilder,
};

use crate::tir::{Tir, ValueInfo, types};

pub fn test() {
    let mut type_cache = TypeCache::new();

    let mut scope = Scope::new()
        .global_statements(
            ["stdlib.h", "stdint.h", "stdatomic.h"]
                .map(|s| GlobalStatement::Include(IncludeBuilder::new_system_with_str(s).build()))
                .to_vec(),
        )
        .global_statement(GlobalStatement::Macro(Macro::Obj(
            ObjMacro::new("RC_IMMORTAL".to_owned())
                .value_with_str("SIZE_MAX")
                .build(),
        )))
        .build();

    let mut v = uiua::Value::from([[1, 2], [3, 4]]);
    let mut w = uiua::Value::from([[5, 6], [7, 8], [9, 10]]);
    v.box_it();
    w.box_it();
    let u = v.couple_infallible(w, false);
    let u = ValueInfo::try_from(u).unwrap();

    // let u = ValueInfo::try_from(uiua::Value::from([[1, 2], [3, 4]])).unwrap();

    let u_entry = type_cache.get(&u, &mut scope);

    let func = Function::new("main".to_owned(), Type::base(BaseType::Int))
        .body(
            Block::new()
                .statement(Statement::Variable(
                    VariableBuilder::new_with_str("test", u_entry.typ.clone())
                        .value(constant(&u, &mut type_cache, &mut scope))
                        .build(),
                ))
                .build(),
        )
        .build();

    scope.global_stmts.push(GlobalStatement::Function(func));

    print!("{scope}");
}

#[derive(Clone)]
struct TypeCacheEntry {
    name: Rc<str>,
    typ: Type,
    destructor: Option<String>,
    inners: Vec<Rc<str>>,
}

struct TypeCache {
    map: HashMap<Rc<str>, TypeCacheEntry>,
}

impl TypeCache {
    fn new() -> Self {
        let map = [
            ("bool", BaseType::Bool),
            ("i64", BaseType::Int64),
            ("f64", BaseType::Double),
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
                    inners: Vec::new(),
                },
            )
        })
        .collect();
        Self { map }
    }

    fn get(&mut self, value_info: &ValueInfo, scope: &mut Scope) -> TypeCacheEntry {
        match value_info {
            ValueInfo::Scalar(scalar_info) => {
                let name = match scalar_info {
                    types::ScalarInfo::Bool(_) => "bool",
                    types::ScalarInfo::Int(_, _) => "i64",
                    types::ScalarInfo::Float(_) => "f64",
                    types::ScalarInfo::Char(_) => "char",
                };
                self.map[name].clone()
            }
            ValueInfo::Array(array_info) => {
                let rank = array_info
                    .sym_shape()
                    .expect("Unranked array raeched codegen stage")
                    .len();
                let elem_entry = self.get(array_info.element_type(), scope);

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

                let destructor_name = format!("{type_name}__drop");
                let typ = struc.to_type();

                let destructor = Function::new(destructor_name.clone(), Type::base(BaseType::Void))
                    .param(ParameterBuilder::new_with_str("arr", typ.clone()).build())
                    .body({
                        let rc_ptr_expr = Expr::new_unary(
                            Expr::new_ptr_mem_access_with_str(
                                Expr::new_mem_access_with_str(
                                    Expr::new_ident_with_str("arr"),
                                    "ptr",
                                ),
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
                                    Expr::new_mem_access_with_str(
                                        Expr::new_ident_with_str("arr"),
                                        "ptr",
                                    ),
                                ))
                                .build(),
                        );
                        let mut_ptr_expr = Expr::new_ident_with_str("ptr");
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
                                    Expr::Int(1),
                                    Expr::new_ident_with_str("memory_order_acq_rel"),
                                ],
                            ))
                            .build(),
                        );

                        let cond = Expr::new_binary(
                            Expr::new_ident_with_str("old_rc"),
                            BinOp::Eq,
                            Expr::UInt(1),
                        );
                        let arr_expr = Expr::new_ident_with_str("arr");
                        let mut then_block = Block::new();
                        if let Some(elem_destr) = elem_entry.destructor {
                            then_block = then_block.statement(Statement::Variable(
                                VariableBuilder::new_with_str("len", Type::base(BaseType::Size))
                                    .value(Expr::UInt(1))
                                    .build(),
                            ));
                            let i_expr = Expr::new_ident_with_str("i");
                            let len_expr = Expr::new_ident_with_str("len");
                            then_block = then_block.statement(Statement::For(
                                ForBuilder::new()
                                    .init(ForInit::Decl(
                                        VariableBuilder::new_with_str(
                                            "i",
                                            Type::base(BaseType::Size),
                                        )
                                        .value(Expr::UInt(0))
                                        .build(),
                                    ))
                                    .cond(Expr::new_binary(
                                        i_expr.clone(),
                                        BinOp::LT,
                                        Expr::UInt(rank as u64),
                                    ))
                                    .step(Expr::new_unary(i_expr.clone(), UnaryOp::PreInc))
                                    .body(
                                        Block::new()
                                            .statement(Statement::Expr(Expr::new_assign(
                                                len_expr.clone(),
                                                AssignOp::MulAssign,
                                                Expr::new_arr_index(
                                                    Expr::new_mem_access_with_str(
                                                        arr_expr.clone(),
                                                        "dims",
                                                    ),
                                                    i_expr.clone(),
                                                ),
                                            )))
                                            .build(),
                                    )
                                    .build(),
                            ));
                            then_block = then_block.statement(Statement::For(
                                ForBuilder::new()
                                    .init(ForInit::Decl(
                                        VariableBuilder::new_with_str(
                                            "i",
                                            Type::base(BaseType::Size),
                                        )
                                        .value(Expr::UInt(0))
                                        .build(),
                                    ))
                                    .cond(Expr::new_binary(i_expr.clone(), BinOp::LT, len_expr))
                                    .step(Expr::new_unary(i_expr.clone(), UnaryOp::PreInc))
                                    .body(
                                        Block::new()
                                            .statement(Statement::Expr(
                                                Expr::new_fn_call_with_name(
                                                    elem_destr,
                                                    vec![Expr::new_arr_index(
                                                        Expr::new_ptr_mem_access_with_str(
                                                            mut_ptr_expr.clone(),
                                                            "data",
                                                        ),
                                                        i_expr,
                                                    )],
                                                ),
                                            ))
                                            .build(),
                                    )
                                    .build(),
                            ));
                        }
                        then_block = then_block.statement(Statement::Expr(
                            Expr::new_fn_call_with_name("free".to_owned(), vec![mut_ptr_expr]),
                        ));
                        Block::new()
                            .statement(rc_immortal_check)
                            .statement(ptr_stmt)
                            .statement(old_rc_stmt)
                            .statement(Statement::If(
                                IfBuilder::new_with_then(cond, then_block.build()).build(),
                            ))
                            .build()
                    })
                    .build();

                scope
                    .global_stmts
                    .push(GlobalStatement::Function(destructor));

                let type_name: Rc<str> = type_name.into();
                let entry = TypeCacheEntry {
                    name: type_name.clone(),
                    typ,
                    destructor: Some(destructor_name),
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

    fn get_by_name(&self, name: &str) -> TypeCacheEntry {
        self.map[name].clone()
    }
}

fn constant(value: &ValueInfo, type_cache: &mut TypeCache, scope: &mut Scope) -> Expr {
    let typ = type_cache.get(value, scope);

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
                    make_const(type_cache.get_by_name(&typ.inners[0]).typ),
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
