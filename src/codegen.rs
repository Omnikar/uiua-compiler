use std::path::Path;
use tamago::{BaseType, Block, FunctionBuilder, ParameterBuilder, Type};

pub(crate) fn codegen(emit_object: bool, output_path: Option<&Path>) -> Result<(), String> {
    let func = FunctionBuilder::new_with_str("my_function", Type::new(BaseType::Int).build())
        .param(ParameterBuilder::new_with_str("param1", Type::new(BaseType::Float).build()).build())
        .body(Block::new().build())
        .build();

    println!("{}", func);
    Ok(())
}
