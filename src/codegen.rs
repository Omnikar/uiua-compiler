use std::fs;
use std::path::Path;
use tamago::{AssignOp, Block, ForBuilder, UnaryOp, VariableBuilder};
use tamago::{
    BaseType, BinOp, BlockBuilder, Expr, FieldBuilder, Function, FunctionBuilder, IntSuffix,
    ModuleBuilder, ParameterBuilder, RenderOptions,
    Statement::{self},
    Struct, StructBuilder, Type, TypeDef, TypeDefBuilder, render,
};

fn had_name(elem: &Type, rank: usize) -> String {
    format!("HAD_{rank}_{}", type_suffix(elem))
}

fn make_had(elem_type: &Type, rank: usize) -> Struct {
    StructBuilder::new_with_str(had_name(elem_type, rank).as_str())
        .field(
            FieldBuilder::new_with_str(
                "strides",
                Type::Array {
                    size: Some(Box::new(Expr::new_int_lit(rank as i128, IntSuffix::None))),
                    of: (Box::new(Type::base(BaseType::Size))),
                },
            )
            .build(),
        )
        .field(
            FieldBuilder::new_with_str(
                "dims",
                Type::Array {
                    size: Some(Box::new(Expr::new_int_lit(rank as i128, IntSuffix::None))),
                    of: (Box::new(Type::base(BaseType::Size))),
                },
            )
            .build(),
        )
        .field(FieldBuilder::new_with_str("offset", Type::base(BaseType::Size)).build())
        .field(FieldBuilder::new_with_str("data", Type::ptr(elem_type.clone())).build())
        .build()
}

fn make_had_typedef(elem_type: &Type, rank: usize) -> TypeDef {
    let name = had_name(elem_type, rank);
    TypeDefBuilder::new_with_str(Type::base(BaseType::Struct(name.clone())), name.as_str()).build()
}

fn type_suffix(t: &Type) -> String {
    // AUTHORSHIP: Claude Sonnet 5.5
    render(t, RenderOptions::default())
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

fn make_add(elem_type: &Type) -> Function {
    let name = format!("add_{}", type_suffix(elem_type));
    FunctionBuilder::new_with_str(name.as_str(), elem_type.clone())
        .param(ParameterBuilder::new("a".to_string(), elem_type.clone()).build())
        .param(ParameterBuilder::new("b".to_string(), elem_type.clone()).build())
        .body(
            BlockBuilder::new()
                .statement(Statement::Return(Some(Expr::new_binary(
                    Expr::new_ident_with_str("a"),
                    BinOp::Add,
                    Expr::new_ident_with_str("b"),
                ))))
                .build(),
        )
        .build()
}

fn make_negate(elem_type: &Type) -> Function {
    let name = format!("negate_{}", type_suffix(elem_type));
    FunctionBuilder::new_with_str(name.as_str(), elem_type.clone())
        .param(ParameterBuilder::new("a".to_string(), elem_type.clone()).build())
        .body(
            BlockBuilder::new()
                .statement(Statement::Return(Some(Expr::new_unary(
                    Expr::new_ident_with_str("a"),
                    UnaryOp::Neg,
                ))))
                .build(),
        )
        .build()
}

fn make_not(elem_type: &Type) -> Function {
    let name = format!("not_{}", type_suffix(elem_type));
    FunctionBuilder::new_with_str(name.as_str(), elem_type.clone())
        .param(ParameterBuilder::new("a".to_string(), elem_type.clone()).build())
        .body(
            BlockBuilder::new()
                .statement(Statement::Return(Some(Expr::new_binary(
                    Expr::Int(1),
                    BinOp::Sub,
                    Expr::new_ident_with_str("a"),
                ))))
                .build(),
        )
        .build()
}

fn make_transpose(elem_type: &Type, rank: usize) -> Function {
    let had = Type::base(BaseType::TypeDef(had_name(elem_type, rank)));
    let idws = |s: &str| Expr::new_ident_with_str(s);

    // out.<field>[i] = a.<field>[(i + 1) % rank]
    let roll = |field: &str| {
        Statement::Expr(Expr::new_assign(
            (|v: &str, f: &str, index: Expr| {
                Expr::new_arr_index(Expr::new_mem_access_with_str(idws(v), f), index)
            })("out", field, idws("i")),
            AssignOp::Assign,
            (|v: &str, f: &str, index: Expr| {
                Expr::new_arr_index(Expr::new_mem_access_with_str(idws(v), f), index)
            })(
                "a",
                field,
                Expr::new_binary(
                    Expr::new_binary(idws("i"), BinOp::Add, Expr::Int(1)),
                    BinOp::Mod,
                    Expr::UInt(rank as _),
                ),
            ),
        ))
    };

    // for (size_t i = 0; i < rank; ++i)
    let loop_ = ForBuilder::new()
        .init_decl(
            VariableBuilder::new_with_str("i", Type::base(BaseType::Size))
                .value(Expr::UInt(0))
                .build(),
        )
        .cond(Expr::new_binary(
            idws("i"),
            BinOp::LT,
            Expr::UInt(rank as _),
        ))
        .step(Expr::new_unary(idws("i"), UnaryOp::PreInc))
        .body(
            Block::new()
                .statement(roll("dims"))
                .statement(roll("strides"))
                .build(),
        )
        .build();

    FunctionBuilder::new_with_str(
        &format!("transpose_{}", had_name(elem_type, rank)),
        had.clone(),
    )
    .param(ParameterBuilder::new_with_str("a", had.clone()).build())
    .body(
        Block::new()
            .statement(Statement::Variable(
                // copy the original HAD and then run the loop on it
                // so we get two strided views of the same array
                VariableBuilder::new_with_str("out", had)
                    .value(idws("a"))
                    .build(),
            ))
            .statement(Statement::For(loop_))
            .statement(Statement::Return(Some(idws("out"))))
            .build(),
    )
    .build()
}

fn make_monadic_pervasive(elem_type: &Type, rank: usize, kernel: &Function) -> Function {
    let had = Type::base(BaseType::TypeDef(had_name(elem_type, rank)));
    let idws = |s: &str| Expr::new_ident_with_str(s);

    // idx = a.offset + i0 * a.strides[0] + ... + i_{rank-1} * a.strides[rank-1]
    let mut idx_expr = Expr::new_mem_access_with_str(idws("a"), "offset");
    for d in 0..rank {
        let iter_var = format!("i{d}");
        let stride = Expr::new_arr_index(
            Expr::new_mem_access_with_str(idws("a"), "strides"),
            Expr::UInt(d as _),
        );
        let term = Expr::new_binary(idws(&iter_var), BinOp::Mul, stride);
        idx_expr = Expr::new_binary(idx_expr, BinOp::Add, term);
    }

    let data_elem = Expr::new_arr_index(
        Expr::new_mem_access_with_str(idws("a"), "data"),
        idws("idx"),
    );
    let kernel_call = Expr::new_fn_call(idws(&kernel.name), vec![data_elem.clone()]);
    let assign_elem = Statement::Expr(Expr::new_assign(data_elem, AssignOp::Assign, kernel_call));

    let mut body = Block::new()
        .statement(Statement::Variable(
            VariableBuilder::new_with_str("idx", Type::base(BaseType::Size))
                .value(idx_expr)
                .build(),
        ))
        .statement(assign_elem)
        .build();

    for d in (0..rank).rev() {
        let iter_var = format!("i{d}");
        let dim = Expr::new_arr_index(
            Expr::new_mem_access_with_str(idws("a"), "dims"),
            Expr::UInt(d as _),
        );
        let loop_ = ForBuilder::new()
            .init_decl(
                VariableBuilder::new_with_str(&iter_var, Type::base(BaseType::Size))
                    .value(Expr::UInt(0))
                    .build(),
            )
            .cond(Expr::new_binary(idws(&iter_var), BinOp::LT, dim))
            .step(Expr::new_unary(idws(&iter_var), UnaryOp::PreInc))
            .body(body)
            .build();
        body = Block::new().statement(Statement::For(loop_)).build(); // wrap it in another layer
    }

    FunctionBuilder::new_with_str(
        &format!("monad_pv_{}_{}", kernel.name, had_name(elem_type, rank)),
        Type::base(BaseType::Void),
    )
    .param(ParameterBuilder::new_with_str("a", had).build())
    .body(body)
    .build()
}

pub(crate) fn codegen(_emit_object: bool, _output_path: Option<&Path>) -> Result<(), String> {
    let rank = 12;

    let float = Type::base(BaseType::UInt8);

    let had = make_had(&float, rank);
    let negate = make_negate(&float);
    let not = make_not(&float);

    let m = ModuleBuilder::new("ua")
        .header_include_system("stddef.h")
        .header_include_system("stdint.h")
        .struct_(had)
        .typedef(make_had_typedef(&float, rank))
        .function(make_add(&float))
        .function(make_monadic_pervasive(&float, rank, &negate))
        .function(make_monadic_pervasive(&float, rank, &not))
        .function(negate)
        .function(not)
        .function(make_transpose(&float, rank))
        .build();

    fs::write("ua.h", m.header()).expect("failed wirting h");
    fs::write("ua.c", m.source()).expect("failed wirting c");
    Ok(())
}
