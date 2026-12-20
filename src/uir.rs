use derive_more::From;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

// Untyped IR, generated directly from Uasm
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Uir {
    pub structs: Vec<Struct>,
    pub enums: Vec<Enum>,
    pub bindings: Vec<Binding>,
    pub main: Option<(Function, usize)>,
    pub spans: Vec<uiua::Span>,
    pub files: Rc<HashMap<PathBuf, String>>,
    pub string_inputs: Rc<[String]>,
}

impl std::fmt::Display for Uir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ron = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::new()).unwrap();
        let ron = crate::generic_ir::flatten_ron_number_lists(&ron);
        write!(f, "{ron}")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Binding {
    pub span: uiua::CodeSpan,
    pub func_id: uiua::FunctionId,
    pub hash: u64,
    pub func: Function,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Struct {
    pub name: String,
    pub fields: Vec<(String, uiua::Type)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Enum {
    pub name: String,
    pub variants: Vec<Struct>,
}

#[derive(Debug, Clone, Copy, PartialEq, From, Serialize, Deserialize)]
pub enum Prim {
    Prim(uiua::Primitive),
    Impl(uiua::ImplPrimitive),
}

#[derive(Debug, Clone, PartialEq, From, Serialize, Deserialize)]
pub enum Node {
    Input,
    Output,
    Constant(uiua::Value),
    FuncPrim(Prim),
    ModPrim(Prim, Vec<Function>),
    Call(uiua::Function),
    CoupleN {
        n: usize,
        boxed: bool,
    },
    FormatString {
        parts: Vec<String>,
        pattern_match: bool,
    },
}
impl crate::generic_ir::FunctionNode for Node {
    fn is_input(&self) -> bool {
        matches!(self, Self::Input)
    }
    fn is_output(&self) -> bool {
        matches!(self, Self::Output)
    }
    fn input() -> Self {
        Self::Input
    }
    fn output() -> Self {
        Self::Output
    }
}

/// A Uiua function represented in UIR
///
/// Graph nodes are expected to be added in program order.
pub type Function = crate::generic_ir::Function<(), Node, usize>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ir_comparison() {
        let func1_s = "
            ((), [
                ([0, 1], Input, [], (), 0),
                ([2], FuncPrim(Prim(ADD)), [0, 1], (), 0),
                ([3], FuncPrim(Prim(MUL)), [0, 1], (), 0),
                ([4], FuncPrim(Prim(SUB)), [2, 3], (), 0),
                ([], Output, [4], (), 0),
            ])
        ";
        let func2_s = "
            ((), [
                ([0, 1], Input, [], (), 0),
                ([2], FuncPrim(Prim(MUL)), [0, 1], (), 0),
                ([3], FuncPrim(Prim(ADD)), [0, 1], (), 0),
                ([4], FuncPrim(Prim(SUB)), [3, 2], (), 0),
                ([], Output, [4], (), 0),
            ])
        ";

        let func1: Function = ron::from_str(func1_s).unwrap();
        let func2: Function = ron::from_str(func2_s).unwrap();

        assert_eq!(func1, func2);
    }
}
