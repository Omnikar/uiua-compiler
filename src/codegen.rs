use std::collections::HashMap;
use std::rc::Rc;
use tamago::{
    BaseType, BinOp, Block, Expr, Field, Function, GlobalStatement, IfBuilder, IncludeBuilder,
    ParameterBuilder, Scope, Statement, Struct, Type, UnaryOp, VariableBuilder,
};

use crate::tir::{Tir, ValueInfo, types};

pub fn tir_to_c(tir: &Tir) -> Scope {
    let mut types: HashMap<Rc<str>, Type> = [
        ("bool", BaseType::Bool),
        ("i64", BaseType::Int64),
        ("f64", BaseType::Double),
        ("char", BaseType::UInt32),
    ]
    .map(|(k, v)| (k.into(), Type::base(v)))
    .into_iter()
    .collect();

    for binding in &tir.bindings {
        binding.func_id.to_string();
    }

    todo!()
}

pub fn test() {
    let mut types: HashMap<Rc<str>, Type> = [
        ("bool", BaseType::Bool),
        ("i64", BaseType::Int64),
        ("f64", BaseType::Double),
        ("char", BaseType::UInt32),
    ]
    .map(|(k, v)| (k.into(), Type::base(v)))
    .into_iter()
    .collect();

    let mut scope = Scope::new()
        .global_statements(
            ["stdlib.h", "stdint.h", "stdatomic.h"]
                .map(|s| GlobalStatement::Include(IncludeBuilder::new_system_with_str(s).build()))
                .to_vec(),
        )
        .build();

    let mut v = uiua::Value::from([[1, 2], [3, 4]]);
    // let mut w = uiua::Value::from([[5, 6], [7, 8], [9, 10]]);
    // v.box_it();
    // w.box_it();
    // let u = v.couple_infallible(w, false);
    // let u = ValueInfo::try_from(u).unwrap();
    let u = ValueInfo::try_from(v).unwrap();

    let (type_name, typ) = mk_type(&u, &mut types, &mut scope);

    let drop_func = Function::new(format!("{type_name}__drop"), Type::base(BaseType::Void))
        .param(ParameterBuilder::new_with_str("arr", typ).build())
        .body({
            let arr_ptr = Expr::new_mem_access(Expr::new_ident_with_str("arr"), "ptr".to_owned());
            let old_rc_stmt = Statement::Variable(
                VariableBuilder::new_with_str("old_rc", Type::base(BaseType::Size))
                    .value({
                        Expr::new_fn_call_with_name(
                            "atomic_fetch_sub_explicit".to_owned(),
                            vec![
                                Expr::new_unary(
                                    Expr::new_ptr_mem_access(arr_ptr.clone(), "rc".to_owned()),
                                    UnaryOp::AddrOf,
                                ),
                                Expr::Int(1),
                                Expr::new_ident_with_str("memory_order_acq_rel"),
                            ],
                        )
                    })
                    .build(),
            );
            let free_check = Statement::If({
                let cond =
                    Expr::new_binary(Expr::new_ident_with_str("old_rc"), BinOp::Eq, Expr::Int(1));
                let then_stmt = Statement::Expr(Expr::new_fn_call_with_name(
                    "free".to_owned(),
                    vec![arr_ptr],
                ));
                IfBuilder::new_with_then(cond, Block::new().statement(then_stmt).build()).build()
            });
            Block::new()
                .statement(old_rc_stmt)
                .statement(free_check)
                .build()
        })
        .build();

    scope
        .global_stmts
        .push(GlobalStatement::Function(drop_func));

    println!("{scope}");
}

fn mk_type(
    value_info: &ValueInfo,
    type_map: &mut HashMap<Rc<str>, Type>,
    scope: &mut Scope,
) -> (Rc<str>, Type) {
    match value_info {
        ValueInfo::Scalar(scalar_info) => {
            let name = match scalar_info {
                types::ScalarInfo::Bool(_) => "bool",
                types::ScalarInfo::Int(_, _) => "i64",
                types::ScalarInfo::Float(_) => "f64",
                types::ScalarInfo::Char(_) => "char",
            };
            (name.into(), type_map[name].clone())
        }
        ValueInfo::Array(array_info) => {
            let rank = array_info
                .sym_shape()
                .expect("Unranked array raeched codegen stage")
                .len();
            let (elem_type_name, elem_type) = mk_type(array_info.element_type(), type_map, scope);

            let type_name = format!("arr{rank}_{elem_type_name}");
            if let Some((name, typ)) = type_map.get_key_value(&*type_name) {
                return (name.clone(), typ.clone());
            }

            let inner_type_name = format!("data_{elem_type_name}");
            let inner_type = type_map
                .entry(inner_type_name.clone().into())
                .or_insert_with(|| {
                    let struc = Struct::new(inner_type_name)
                        .field(Field::new("rc".to_owned(), Type::raw("atomic_size_t")).build())
                        .field(
                            Field::new("data".to_owned(), Type::array(elem_type.clone(), None))
                                .build(),
                        )
                        .build();
                    scope
                        .global_stmts
                        .push(GlobalStatement::Struct(struc.clone()));
                    struc.to_type()
                });

            let struc = Struct::new(type_name.clone())
                .field(Field::new("ptr".to_owned(), Type::ptr(inner_type.clone())).build())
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
            let typ = struc.to_type();

            let entry = type_map.entry(type_name.into()).insert_entry(typ);
            (entry.key().clone(), entry.get().clone())
        }
        ValueInfo::Map(_) => todo!(),
        ValueInfo::Struct(_) => todo!(),
        ValueInfo::Enum(_) => todo!(),
    }
}
