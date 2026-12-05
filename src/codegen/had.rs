use tamago::{BaseType, Expr, FieldBuilder, IntSuffix, RenderOptions, Struct, StructBuilder, Type, TypeDef, TypeDefBuilder, render};

pub(super) fn had_name(elem: &Type, rank: usize) -> String {
    format!("HAD_{rank}_{}", type_suffix(elem))
}

pub(super) fn make_had(elem_type: &Type, rank: usize) -> Struct {
    StructBuilder::new_with_str(had_name(elem_type, rank).as_str())
        .field(
            FieldBuilder::new_with_str(
                "strides",
                Type::Array {
                    size: Some(Box::new(Expr::new_int_lit(rank as i128, IntSuffix::None))),
                    of: Box::new(Type::base(BaseType::Size)),
                },
            )
            .build(),
        )
        .field(
            FieldBuilder::new_with_str(
                "dims",
                Type::Array {
                    size: Some(Box::new(Expr::new_int_lit(rank as i128, IntSuffix::None))),
                    of: Box::new(Type::base(BaseType::Size)),
                },
            )
            .build(),
        )
        .field(FieldBuilder::new_with_str("offset", Type::base(BaseType::Size)).build())
        .field(FieldBuilder::new_with_str("data", Type::ptr(elem_type.clone())).build())
        .build()
}

pub(super) fn make_had_typedef(elem_type: &Type, rank: usize) -> TypeDef {
    let name = had_name(elem_type, rank);
    TypeDefBuilder::new_with_str(Type::base(BaseType::Struct(name.clone())), name.as_str()).build()
}

pub(super) fn type_suffix(t: &Type) -> String {
    // AUTHORSHIP: Claude Sonnet 5.5
    render(t, RenderOptions::default())
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}
