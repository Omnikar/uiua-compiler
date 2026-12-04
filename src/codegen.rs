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

pub(crate) fn codegen(_emit_object: bool, _output_path: Option<&Path>) -> Result<(), String> {
    let mut m = ModuleBuilder::new("value");

    let float = Type::base(BaseType::Float);

    let had = make_had(&float, 2);
    m = m.struct_(had);
    m = m.typedef(make_had_typedef(&float, 2));

    let f = make_add(&float);
    m = m.function(f.clone());
    // m = m.function(make_elementwise_shapematched_op(&f, 2));

    let m = m.build();

    print!("{}", m.header());
    print!("{}", m.source());
    Ok(())
}
