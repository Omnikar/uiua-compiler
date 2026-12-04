use std::path::Path;
use tamago::{
    BaseType, BinOp, BlockBuilder, Expr, FieldBuilder, Function, FunctionBuilder, IntSuffix,
    ModuleBuilder, Parameter, ParameterBuilder, Struct, StructBuilder, Type, TypeDef,
    TypeDefBuilder,
};

fn make_had(elem_type: BaseType, rank: usize) -> Struct {
    StructBuilder::new_with_str(&format!("HAD_{rank}"))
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
        .field(FieldBuilder::new_with_str("data", Type::ptr(Type::base(elem_type))).build())
        .build()
}

fn make_had_typedef(rank: usize) -> TypeDef {
    let name = format!("HAD_{rank}");
    TypeDefBuilder::new_with_str(Type::base(BaseType::Struct(name.clone())), name.as_str()).build()
}

fn make_add(elem_type_name: &str, elem_type: BaseType) -> Function {
    FunctionBuilder::new_with_str(
        format!("add_{elem_type_name}").as_str(),
        Type::base(elem_type.clone()),
    )
    .param(ParameterBuilder::new("a".to_string(), Type::base(elem_type.clone())).build())
    .param(ParameterBuilder::new("b".to_string(), Type::base(elem_type.clone())).build())
    .body(
        BlockBuilder::new()
            .statement(tamago::Statement::Return(Some(Expr::new_binary(
                Expr::new_ident_with_str("a"),
                BinOp::Add,
                Expr::new_ident_with_str("b"),
            ))))
            .build(),
    )
    .build()
}

// fn make_elementwise_shapematched_op() -> TypeDef {
//     let fn
// }

pub(crate) fn codegen(_emit_object: bool, _output_path: Option<&Path>) -> Result<(), String> {
    let mut m = ModuleBuilder::new("value");

    for i in 1..=8 {
        let had = make_had(BaseType::Float, i);
        m = m.struct_(had);
        m = m.typedef(make_had_typedef(i));
    }

    m = m.function(make_add("float", BaseType::Float));

    let m = m.build();

    print!("{}", m.header());
    print!("{}", m.source());
    Ok(())
}
