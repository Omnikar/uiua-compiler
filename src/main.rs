#![warn(clippy::pedantic, clippy::allow_attributes)]
#![expect(
    clippy::items_after_statements,
    clippy::match_wildcard_for_single_variants,
    clippy::needless_pass_by_value
)]

mod generic_ir;
mod uir;
mod tir;

/// Simulation of data flow through a program and initial IR construction
mod data_flow;
/// Static analysis of type, rank, and shape
mod analysis;
/// Generation of C code
mod codegen;
/// Invocation of the system C compiler to produce a final binary
mod invoke_c_compiler;
/// Invocation of clang-format to format the generated C when available
mod clang_format;

#[cfg(feature = "lsp")]
mod lsp;

use clap::Parser;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(about = "Uiua native compiler")]
enum Args {
    #[command(about = "Run compiler")]
    Compile(CompileArgs),
    #[command(about = "Run language server")]
    Lsp(LspArgs),
}

#[derive(clap::Args, Debug)]
struct CompileArgs {
    #[arg(help = "Input file path (- for stdin)")]
    filepath: PathBuf,
    #[arg(short, help = "Output file path")]
    output: Option<PathBuf>,
    // TODO: Infer based on output filename extension when not provided
    #[arg(long, value_enum, default_value_t = EmitFormat::Bin)]
    emit: EmitFormat,
    #[arg(
        long = "cc-arg",
        value_name = "ARG",
        action = clap::ArgAction::Append,
        allow_hyphen_values = true,
        conflicts_with = "emit",
        help = "Pass an argument to the C compiler",
    )]
    cc_args: Vec<OsString>,
}

#[derive(clap::Args, Debug)]
struct LspArgs {
    #[arg(long, help = "Open graph viewer on LSP startup")]
    open_graph: bool,
    #[arg(long, help = "Set the port at which the graph viewer listens")]
    graph_port: Option<u16>,
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
enum EmitFormat {
    #[value(skip)]
    Ua,
    Uasm,
    Dot,
    Uir,
    Tir,
    C,
    Bin,
}
impl std::fmt::Display for EmitFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match clap::ValueEnum::to_possible_value(self) {
            Some(val) => val.get_name().fmt(f),
            None => write!(f, "given format"),
        }
    }
}

#[derive(thiserror::Error, Debug)]
enum ProgramError {
    #[error("{0}")]
    ClapError(#[from] clap::Error),

    #[error("Unknown file type{}", .0.as_ref().map_or_else(String::new, |x| format!(": {x}")))]
    UnknownFileType(Option<String>),

    #[error("Cannot convert from {0} to {1}")]
    InvalidConversion(EmitFormat, EmitFormat),

    #[error("{0}")]
    IoError(#[from] std::io::Error),

    #[error("{0}")]
    InterpreterError(#[from] uiua::UiuaError),

    #[error("{0}")]
    DataFlowError(#[from] data_flow::Error),

    #[error("{0}")]
    AnalysisError(#[from] analysis::Error),

    #[error("{0}")]
    DeserializeError(#[from] ron::error::SpannedError),

    #[cfg(feature = "lsp")]
    #[error("{0}")]
    LspError(#[from] lsp::LspError),

    #[error("{0}")]
    Other(String),
}

impl From<String> for ProgramError {
    fn from(message: String) -> Self {
        ProgramError::Other(message)
    }
}

// As clippy warns, the data contained in these variants are quite large and variable in size, so they are stored behind pointers
#[derive(Debug)]
enum LoweringState {
    Ua(PathBuf),
    UaStr(String),
    Uasm(Box<uiua::Assembly>),
    Uir(Box<uir::Uir>),
    Tir(Box<tir::Tir>),
    C(tamago::Scope),
    Dot(String),
}
impl LoweringState {
    fn cur_format(&self) -> EmitFormat {
        match self {
            Self::Ua(_) | Self::UaStr(_) => EmitFormat::Ua,
            Self::Uasm(_) => EmitFormat::Uasm,
            Self::Uir(_) => EmitFormat::Uir,
            Self::Tir(_) => EmitFormat::Tir,
            Self::C(_) => EmitFormat::C,
            Self::Dot(_) => EmitFormat::Dot,
        }
    }

    fn convert_to(self, format: EmitFormat) -> Result<Self, ProgramError> {
        use EmitFormat as Ef;
        use LoweringState as Ls;
        Ok(match (&self, format) {
            _ if self.cur_format() == format => self,
            (Ls::Ua(ua_path), Ef::Uasm) => Ls::Uasm(Box::new(
                uiua::Compiler::with_backend(uiua::NativeSys)
                    .pre_eval_mode(uiua::PreEvalMode::Lazy)
                    .load_file(ua_path)?
                    .finish(),
            )),
            (Ls::UaStr(ua_text), Ef::Uasm) => Ls::Uasm(Box::new(
                uiua::Compiler::with_backend(uiua::NativeSys)
                    .pre_eval_mode(uiua::PreEvalMode::Lazy)
                    .load_str(ua_text)?
                    .finish(),
            )),
            (Ls::Uasm(uasm), Ef::Uir) => Ls::Uir(Box::new(data_flow::construct_uir(uasm)?)),
            (Ls::Uir(uir), Ef::Dot) => {
                let mut result = String::new();
                for (func, name) in uir
                    .bindings
                    .iter()
                    .map(|binding| (&binding.func, binding.func_id.to_string()))
                    .chain(uir.main.as_ref().map(|(func, _)| (func, "main".into())))
                {
                    let dot = petgraph::dot::Dot::new(&func.graph);
                    let mut dot_s = format!("{dot:?}")
                        .strip_prefix("digraph {\n")
                        .unwrap()
                        .to_owned();
                    dot_s = format!(
                        r#"digraph {{
    node [shape=box]
    node [fontname="Uiua386"]
    edge [fontname="Uiua386"]
    label = "{name}"
    labelloc = "t"
{dot_s}"#
                    );
                    result.push_str(&dot_s);
                }
                Self::Dot(result)
            }
            (Ls::Uir(uir), Ef::Tir) => Ls::Tir(Box::new(analysis::construct_tir(uir)?)),
            (Ls::Tir(tir), Ef::C) => Ls::C(codegen::tir_to_c(tir)),
            (Ls::Ua(_) | Ls::UaStr(_), ef) => self.convert_to(Ef::Uasm)?.convert_to(ef)?,
            (Ls::Uasm(_), ef) => self.convert_to(Ef::Uir)?.convert_to(ef)?,
            (Ls::Uir(_), ef) => self.convert_to(Ef::Tir)?.convert_to(ef)?,
            (Ls::Tir(_), ef) => self.convert_to(Ef::C)?.convert_to(ef)?,
            _ => return Err(ProgramError::InvalidConversion(self.cur_format(), format)),
        })
    }

    fn write_output(&self, output: &mut dyn Write) -> Result<(), ProgramError> {
        use LoweringState as Ls;
        match self {
            Ls::Ua(_) | Ls::UaStr(_) => unreachable!(),
            Ls::Uasm(uasm) => {
                writeln!(output, "{}", uasm.to_uasm())?;
            }
            Ls::Uir(uir) => {
                writeln!(output, "{uir}")?;
            }
            Ls::Tir(tir) => {
                writeln!(output, "{tir}")?;
            }
            Ls::C(c) => {
                write!(output, "{}", clang_format::format_c(c.to_string()))?;
            }
            Ls::Dot(s) => {
                writeln!(output, "{s}")?;
            }
        }
        Ok(())
    }
}

fn run_compiler(args: CompileArgs) -> Result<(), ProgramError> {
    let path = args.filepath;
    let mut state = match path.extension() {
        Some(ext) if ext == "ua" => LoweringState::Ua(path.clone()),
        Some(ext) if ext == "uasm" => {
            let uasm_text = std::fs::read_to_string(&path)?;
            LoweringState::Uasm(Box::new(uiua::Assembly::from_uasm(&uasm_text)?))
        }
        Some(ext) if ext == "uir" => {
            let uir_text = std::fs::read_to_string(&path)?;
            let uir: uir::Uir = ron::from_str(&uir_text)?;
            LoweringState::Uir(Box::new(uir))
        }
        Some(ext) if ext == "tir" => {
            let tir_text = std::fs::read_to_string(&path)?;
            let tir: tir::Tir = ron::from_str(&tir_text)?;
            LoweringState::Tir(Box::new(tir))
        }
        None if path.as_os_str() == "-" => {
            let mut ua_text = String::new();
            std::io::stdin().read_to_string(&mut ua_text)?;
            LoweringState::UaStr(ua_text)
        }
        ext => {
            return Err(ProgramError::UnknownFileType(
                ext.map(|x| x.to_string_lossy().into_owned()),
            ));
        }
    };

    if let EmitFormat::Bin = args.emit {
        let LoweringState::C(scope) = state.convert_to(EmitFormat::C)? else {
            unreachable!()
        };
        let output_path = args.output.as_deref().unwrap_or("a.out".as_ref());
        let c_text = scope.to_string();
        invoke_c_compiler::compile_c(&c_text, output_path, args.cc_args)?;
        Ok(())
    } else {
        state = state.convert_to(args.emit)?;

        let mut output: Box<dyn Write> = if let Some(filename) = &args.output {
            Box::new(std::fs::File::create(filename)?)
        } else if args.emit == EmitFormat::Bin {
            let filename = path.file_stem().unwrap();
            Box::new(std::fs::File::create(filename)?)
        } else {
            Box::new(std::io::stdout())
        };

        state.write_output(&mut output)
    }
}

fn run() -> Result<(), ProgramError> {
    match Args::try_parse()? {
        Args::Compile(compile_args) => run_compiler(compile_args),
        Args::Lsp(lsp_args) => cfg_select! {
            feature = "lsp" => {
                lsp::run_lsp(lsp_args).map_err(ProgramError::from)
            }
            _ => {
                Err(ProgramError::Other("This version of the compiler was built with the `lsp` feature disabled".to_owned()))
            }
        },
    }
}

fn main() {
    let Err(err) = run() else { return };

    match err {
        ProgramError::ClapError(err) => err.exit(),
        ProgramError::AnalysisError(analysis::Error::FancyError(err)) => err.eprint(),
        err => eprintln!("error: {err}"),
    }
    std::process::exit(1);
}
