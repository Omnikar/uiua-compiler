use tamago::{
    BaseType, Expr, FieldBuilder, IntSuffix, RenderOptions, Struct, StructBuilder, Type, TypeDef,
    TypeDefBuilder, render,
};

use crate::codegen::had::type_suffix;

pub(super) fn sa_name(elem_type: &Type, shape: &[usize]) -> String {
    let s = shape
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<String>>() // this isn't so bad after all
        .join("_");
    format!("SA_{}__{}", type_suffix(elem_type), s)
}

pub(super) fn make_stack_array(elem_type: &Type, shape: &[usize]) -> TypeDef {
    let name = sa_name(elem_type, &shape);
    TypeDefBuilder::new_with_str(
        Type::array(
            elem_type.clone(),
            Some(Expr::UInt(shape.iter().product::<usize>() as u64)),
        ),
        name.as_str(),
    )
    .build()
}
