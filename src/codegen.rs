use tamago::{BaseType, Block, FunctionBuilder, ParameterBuilder, Type};

use clap::{Args, ValueEnum};
use inkwell::targets::{TargetMachine, TargetTriple};
use std::path::Path;

#[derive(Args, Debug, Clone)]
pub struct TargetArgs {
    /// LLVM target triple
    #[arg(long)]
    pub target: Option<String>,

    /// Target CPU (eg 'apple-m2')
    #[arg(long)]
    pub cpu: Option<String>,

    /// Target features (eg '+thumb-mode,+vfp4' for embedded)
    #[arg(long, default_value = "")]
    pub features: String,

    /// Optimization level
    #[arg(short = 'O', long = "opt", value_enum, default_value_t = OptLevel::None)]
    pub opt_level: OptLevel,

    /// Relocation model
    #[arg(long, value_enum, default_value_t = Reloc::Default)]
    pub reloc_mode: Reloc,

    /// Code model
    #[arg(long, value_enum, default_value_t = CodeModelArg::Default)]
    pub code_model: CodeModelArg,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptLevel {
    None,
    Less,
    Default,
    Aggressive,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reloc {
    Default,
    Static,
    Pic,
    DynamicNoPic,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeModelArg {
    Default,
    Small,
    Kernel,
    Medium,
    Large,
}

impl TargetArgs {
    pub fn create_target_machine(&self) -> Result<(TargetMachine, TargetTriple), String> {
        todo!()
    }
}

pub(crate) fn codegen(
    target_args: &TargetArgs,
    emit_object: bool,
    output_path: Option<&Path>,
) -> Result<(), String> {
    let func = FunctionBuilder::new_with_str("my_function", Type::new(BaseType::Int).build())
        .param(ParameterBuilder::new_with_str("param1", Type::new(BaseType::Float).build()).build())
        .body(Block::new().build())
        .build();

    println!("{}", func);
    Ok(())
}
