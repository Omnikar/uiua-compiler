use std::path::Path;
use tamago::{
    BaseType, Expr, FieldBuilder, IntSuffix, ModuleBuilder, Struct, StructBuilder, Type, TypeDef,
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

pub(crate) fn codegen(_emit_object: bool, _output_path: Option<&Path>) -> Result<(), String> {
    let mut m = ModuleBuilder::new("value");

    for i in 1..=8 {
        let had = make_had(BaseType::Float, i);
        m = m.struct_(had);
        m = m.typedef(make_had_typedef(i));
    }

    let m = m.build();

    print!("{}", m.header());
    print!("{}", m.source());
    Ok(())
}
