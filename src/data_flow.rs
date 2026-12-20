//! Conversion of Uasm into data flow DAGs, creation of UIR

use itertools::Itertools;
use std::collections::{HashMap, HashSet};

use crate::generic_ir::{Graph, NodeIndex};
use crate::uir::{Binding, Enum, Function, Node, Struct, Uir};

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("{0}")]
    UiuaError(#[from] uiua::UiuaError),
    #[error("{0}")]
    Other(String),
}

/// (node index, output index)
type Stack = Vec<(NodeIndex, usize)>;
struct WorkingFuncGraph {
    graph: Graph<Node>,
    input_idx: NodeIndex,
    stack: Stack,
    under_stack: Stack,
    arg_count: usize,
    spans: HashMap<NodeIndex, usize>,
}

impl WorkingFuncGraph {
    fn empty() -> Self {
        let mut graph = Graph::new();
        let input_idx = graph.add_node(Node::Input);
        Self {
            graph,
            input_idx,
            stack: Stack::new(),
            under_stack: Stack::new(),
            arg_count: 0,
            spans: HashMap::new(),
        }
    }
    /// Add arguments to the function to meet a minimum number on the stack
    fn extend_args(&mut self, min_args: usize) {
        for _ in 0..min_args.saturating_sub(self.stack.len()) {
            self.stack.insert(0, (self.input_idx, self.arg_count));
            self.arg_count += 1;
        }
    }

    // If any of the following `unwrap`s or indexing operations panic, it is a compiler bug.

    /// Pop and return the top stack value
    fn stack_pop(&mut self) -> (NodeIndex, usize) {
        self.stack.pop().unwrap()
    }
    /// Read the top stack value without popping it
    fn stack_top(&self) -> (NodeIndex, usize) {
        *self.stack.last().unwrap()
    }
    /// Read the nth stack value from the top, where 0 indicates the top stack value
    fn stack_n(&self, n: usize) -> (NodeIndex, usize) {
        self.stack[self.stack.len() - n - 1]
    }
}

pub fn construct_uir(uasm: &uiua::Assembly) -> Result<Uir, Error> {
    let mut uir = Uir {
        structs: Vec::new(),
        enums: Vec::new(),
        bindings: Vec::new(),
        main: None,
        spans: uasm.spans.iter().cloned().collect(),
        files: std::rc::Rc::new(
            uasm.inputs
                .files
                .iter()
                .map(|entry| (entry.key().clone(), entry.value().to_string()))
                .collect(),
        ),
        string_inputs: uasm.inputs.strings.iter().map(Into::into).collect(),
    };

    let ignored_bindings = collect_structs_and_enums(uasm, &mut uir);

    // Binding indices are based on the index at which they appear in the Uasm,
    // so enumerating the index map is enough to get them
    for (binding_idx, binding_info) in uasm.bindings.iter().enumerate() {
        use uiua::BindingKind as Bk;
        match &binding_info.kind {
            // Skip bindings that are known to refer to generated constructors and accessors for data defs
            Bk::Func(function) if !ignored_bindings.contains(&binding_idx) => {
                let uiua_node = &uasm[function];
                let binding = Binding {
                    span: binding_info.span.clone(),
                    func_id: function.id.clone(),
                    hash: function.hash(),
                    func: simulate_data_flow(uiua_node)?,
                };
                uir.bindings.push(binding);
            }
            Bk::Const(_value) => {
                // Constants are currently not compiled into the IR
            }
            _ => {}
        }
    }
    if !uasm.root.is_empty() {
        let func = simulate_data_flow(&uasm.root)?;
        uir.main = Some((func, uasm.root.span().unwrap_or(0)));
    }

    Ok(uir)
}

// --- Data flow analysis ---

fn simulate_data_flow(uiua_node: &uiua::Node) -> Result<Function, Error> {
    let mut func_graph = WorkingFuncGraph::empty();
    let mut node_metas = HashMap::new();
    process_node(uiua_node, &mut func_graph, &mut node_metas)?;
    let output_idx = func_graph.graph.add_node(Node::Output);
    let n_ins = func_graph
        .graph
        .edges_directed(func_graph.input_idx, petgraph::Direction::Incoming)
        .map(|e| e.weight().0)
        .max()
        .map_or(0, |x| x + 1);
    node_metas.insert(func_graph.input_idx, n_ins);
    node_metas.insert(output_idx, 0);
    for (in_i, (node_idx, out_i)) in func_graph.stack.into_iter().rev().enumerate() {
        func_graph
            .graph
            .add_edge(output_idx, node_idx, (out_i, in_i));
    }
    // let node_metas = func_graph.graph.node_indices().map(|k| (k, ())).collect();
    Ok(Function {
        meta: (),
        graph: func_graph.graph,
        input_idx: func_graph.input_idx,
        output_idx,
        node_metas,
        spans: func_graph.spans,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "This function comprises one giant `match` block for handling stack manipulation"
)]
fn process_node(
    uiua_node: &uiua::Node,
    func_graph: &mut WorkingFuncGraph,
    node_metas: &mut HashMap<NodeIndex, usize>,
) -> Result<(), Error> {
    let mut sig = uiua_node.sig().map_err(|e| Error::Other(e.to_string()))?;
    func_graph.extend_args(sig.args());

    // NOTE: Nodes must be added in an order corresponding to the order in which they would execute
    use uiua::ImplPrimitive as Ip;
    use uiua::Node as UNode;
    use uiua::Primitive as Pr;
    match uiua_node {
        UNode::CustomInverse(custom_inverse, _span) => {
            let uiua_node = custom_inverse
                .normal
                .as_ref()
                .map_err(|e| Error::Other(e.to_string()))?;
            process_node(&uiua_node.node, func_graph, node_metas)?;
        }
        UNode::PushUnder(n, _span) => func_graph
            .under_stack
            .extend(drain_top_n(&mut func_graph.stack, *n).rev()),
        UNode::CopyToUnder(n, _span) => func_graph
            .under_stack
            .extend(top_n(&func_graph.stack, *n).iter().rev()),
        UNode::PopUnder(n, _span) => func_graph
            .stack
            .extend(drain_top_n(&mut func_graph.under_stack, *n)),
        UNode::Prim(Pr::Identity, _span) => {}
        UNode::Prim(Pr::Pop, _span) => {
            func_graph.stack_pop();
        }
        UNode::Prim(Pr::Dup, _span) => {
            func_graph.stack.push(func_graph.stack_top());
        }
        UNode::Prim(Pr::Flip, _span) => {
            let i = func_graph.stack.len() - 2;
            func_graph.stack[i..].reverse();
        }
        UNode::Mod(Pr::On, funcs, _span) => {
            let func = &funcs[0];
            let preserved = func_graph.stack_top();
            process_node(&func.node, func_graph, node_metas)?;
            func_graph.stack.push(preserved);
        }
        UNode::ImplMod(Ip::OnSub(n), funcs, _span) => {
            let func = &funcs[0];
            let mut preserved = top_n(&func_graph.stack, *n).to_vec();
            process_node(&func.node, func_graph, node_metas)?;
            func_graph.stack.append(&mut preserved);
        }
        UNode::Mod(Pr::By, funcs, _span) => {
            let func = &funcs[0];
            let n_args = func.sig.args();
            let preserved = func_graph.stack_n(n_args - 1);
            func_graph
                .stack
                .insert(func_graph.stack.len() - n_args, preserved);
            process_node(&func.node, func_graph, node_metas)?;
        }
        UNode::ImplMod(Ip::BySub(n), funcs, _span) => {
            let func = &funcs[0];
            let n_args = func.sig.args();
            let start_i = func_graph.stack.len() - n_args;
            let preserved = func_graph.stack[start_i..start_i + n].to_vec();
            func_graph.stack.splice(start_i..start_i, preserved);
            process_node(&func.node, func_graph, node_metas)?;
        }
        UNode::Mod(Pr::Off, funcs, _span) => {
            let func = &funcs[0];
            let n_args = func.sig.args();
            let preserved = func_graph.stack_top();
            func_graph
                .stack
                .insert(func_graph.stack.len() - n_args, preserved);
            process_node(&func.node, func_graph, node_metas)?;
        }
        UNode::ImplMod(Ip::OffSub(n), funcs, _span) => {
            let func = &funcs[0];
            let n_args = func.sig.args();
            let start_i = func_graph.stack.len() - n_args;
            let preserved = top_n(&func_graph.stack, *n).to_vec();
            func_graph.stack.splice(start_i..start_i, preserved);
            process_node(&func.node, func_graph, node_metas)?;
        }
        UNode::Mod(Pr::With, funcs, _span) => {
            let func = &funcs[0];
            let n_args = func.sig.args();
            let preserved = func_graph.stack_n(n_args - 1);
            process_node(&func.node, func_graph, node_metas)?;
            func_graph.stack.push(preserved);
        }
        UNode::ImplMod(Ip::WithSub(n), funcs, _span) => {
            let func = &funcs[0];
            let n_args = func.sig.args();
            let start_i = func_graph.stack.len() - n_args;
            let mut preserved = func_graph.stack[start_i..start_i + n].to_vec();
            process_node(&func.node, func_graph, node_metas)?;
            func_graph.stack.append(&mut preserved);
        }
        UNode::Mod(Pr::Dip, funcs, _span) => {
            let func = &funcs[0];
            let skipped = func_graph.stack_pop();
            process_node(&func.node, func_graph, node_metas)?;
            func_graph.stack.push(skipped);
        }
        UNode::ImplMod(Ip::DipN(n), funcs, _span) => {
            let func = &funcs[0];
            let mut skipped = drain_top_n(&mut func_graph.stack, *n).collect_vec();
            process_node(&func.node, func_graph, node_metas)?;
            func_graph.stack.append(&mut skipped);
        }
        UNode::Mod(Pr::Fork, funcs, _span) => {
            let reused = drain_top_n(&mut func_graph.stack, sig.args()).collect_vec();
            for func in funcs.iter().rev() {
                func_graph
                    .stack
                    .extend_from_slice(top_n(&reused, func.sig.args()));
                process_node(&func.node, func_graph, node_metas)?;
            }
        }
        UNode::Mod(Pr::Bracket, funcs, _span) => {
            let mut args = drain_top_n(&mut func_graph.stack, sig.args())
                .rev()
                .collect_vec();
            for func in funcs.iter().rev() {
                func_graph
                    .stack
                    .extend(drain_top_n(&mut args, func.sig.args()).rev());
                process_node(&func.node, func_graph, node_metas)?;
            }
        }
        UNode::ImplMod(Ip::SidedBracket(sided_subscript), funcs, _span) => {
            sided_bracket(Some(sided_subscript), funcs.iter(), func_graph, node_metas)?;
        }
        UNode::Mod(Pr::Below, funcs, _span) => {
            let func = &funcs[0];
            func_graph
                .stack
                .extend(top_n(&func_graph.stack, func.sig.args()).to_vec());
            process_node(&func.node, func_graph, node_metas)?;
        }
        UNode::Mod(Pr::Above, funcs, _span) => {
            let func = &funcs[0];
            let saved = top_n(&func_graph.stack, func.sig.args()).to_vec();
            process_node(&func.node, func_graph, node_metas)?;
            func_graph.stack.extend(saved);
        }
        UNode::Mod(Pr::Both, funcs, _span) => {
            let func = &funcs[0];
            let saved = drain_top_n(&mut func_graph.stack, func.sig.args()).collect_vec();
            process_node(&func.node, func_graph, node_metas)?;
            func_graph.stack.extend(saved);
            process_node(&func.node, func_graph, node_metas)?;
        }
        UNode::ImplMod(Ip::BothImpl(subscript), funcs, _span) => {
            let func = &funcs[0];
            let n = subscript.num.unwrap_or(2) as usize;
            sided_bracket(
                subscript.side.as_ref(),
                std::iter::repeat_n(func, n),
                func_graph,
                node_metas,
            )?;
        }
        UNode::Run(sub_nodes) => {
            for sub_node in sub_nodes {
                process_node(sub_node, func_graph, node_metas)?;
            }
        }
        UNode::Push(value, span) => {
            let new_node_idx = func_graph.graph.add_node(Node::Constant(value.clone()));
            node_metas.insert(new_node_idx, 1);
            func_graph.stack.push((new_node_idx, 0));
            func_graph.spans.insert(new_node_idx, *span);
        }
        // --- Unimplemented fillers ---
        UNode::TrackCaller(sig_node) => {
            process_node(&sig_node.node, func_graph, node_metas)?;
        }
        UNode::Label(..) | UNode::RemoveLabel(..) => {}
        // ---
        _ if let Some((node, span)) = {
            match uiua_node {
                UNode::Prim(prim, span) => Some((Node::FuncPrim((*prim).into()), span)),
                UNode::ImplPrim(impl_prim, span) => {
                    Some((Node::FuncPrim((*impl_prim).into()), span))
                }
                UNode::Mod(prim, funcs, span) => Some((
                    Node::ModPrim(
                        (*prim).into(),
                        funcs
                            .iter()
                            .map(|sig_node| simulate_data_flow(&sig_node.node))
                            .collect::<Result<Vec<_>, _>>()?,
                    ),
                    span,
                )),
                UNode::ImplMod(impl_prim, funcs, span) => Some((
                    Node::ModPrim(
                        (*impl_prim).into(),
                        funcs
                            .iter()
                            .map(|sig_node| simulate_data_flow(&sig_node.node))
                            .collect::<Result<Vec<_>, _>>()?,
                    ),
                    span,
                )),
                UNode::Call(func, span) => Some((Node::Call(func.clone()), span)),
                UNode::Array {
                    len,
                    inner,
                    boxed,
                    span,
                    ..
                } => {
                    process_node(inner, func_graph, node_metas)?;
                    sig = uiua::Signature::new(*len, 1);
                    Some((
                        Node::CoupleN {
                            n: *len,
                            boxed: *boxed,
                        },
                        span,
                    ))
                }
                UNode::Format(parts, span) => Some((
                    Node::FormatString {
                        parts: parts.iter().map(Into::into).collect(),
                        pattern_match: false,
                    },
                    span,
                )),
                UNode::MatchFormatPattern(parts, span) => Some((
                    Node::FormatString {
                        parts: parts.iter().map(Into::into).collect(),
                        pattern_match: true,
                    },
                    span,
                )),
                _ => None,
            }
        } =>
        {
            let new_node_idx = func_graph.graph.add_node(node);
            node_metas.insert(new_node_idx, sig.outputs());
            func_graph.spans.insert(new_node_idx, *span);
            for (in_i, (arg, out_i)) in func_graph
                .stack
                .drain(func_graph.stack.len() - sig.args()..)
                .rev()
                .enumerate()
            {
                // Each edge is given a weight consisting of a tuple of two numbers. The first number indicates which output from the depended-upon node is being used, and the second number indicates which input for the dependent node it is used for.
                // So a `Sub` node will have two arrows pointing out of it, one arrow will have weight (_, 0), corresponding to the left argument, and the other arrow will have weight (_, 1), corresponding to the right argument.
                // As another example, consider an `UnKeep` node. An arrow pointing toward it with weight (0, _) indicates that something is using the run-length output, whereas an arrow pointing toward it with weight (1, _) indicates that something is using the adjacent-deduplicated output.
                func_graph.graph.add_edge(new_node_idx, arg, (out_i, in_i));
            }

            for out_i in (0..sig.outputs()).rev() {
                func_graph.stack.push((new_node_idx, out_i));
            }
        }
        _ => todo!("{:?}", uiua_node),
    }

    Ok(())
}

fn top_n<T>(slice: &[T], n: usize) -> &[T] {
    &slice[slice.len() - n..]
}

fn drain_top_n<T>(stack: &mut Vec<T>, n: usize) -> impl DoubleEndedIterator<Item = T> {
    stack.drain(stack.len() - n..)
}

fn sided_bracket<'a>(
    subscript: Option<&uiua::SidedSubscript>,
    funcs: impl Iterator<Item = &'a uiua::SigNode>,
    func_graph: &mut WorkingFuncGraph,
    node_metas: &mut HashMap<NodeIndex, usize>,
) -> Result<(), Error> {
    let funcs = funcs.collect_vec();

    let (top_save_n, bot_save_n) = match subscript {
        Some(side_sub) => {
            let n = side_sub.n.unwrap_or(1);
            match side_sub.side {
                uiua::SubSide::Left => (n, 0),
                uiua::SubSide::Right => (0, n),
            }
        }
        None => (0, 0),
    };
    let saved_top = drain_top_n(&mut func_graph.stack, top_save_n).collect_vec();

    let not_saved_counts = funcs
        .iter()
        .map(|func| func.sig.args().saturating_sub(top_save_n + bot_save_n))
        .collect_vec();

    let mut not_saved_args = drain_top_n(&mut func_graph.stack, not_saved_counts.iter().sum())
        .rev()
        .collect_vec();

    let saved_bot = drain_top_n(&mut func_graph.stack, bot_save_n).collect_vec();

    for (func, not_saved_n) in funcs.into_iter().zip(not_saved_counts).rev() {
        func_graph.stack.extend_from_slice(&saved_bot);
        func_graph
            .stack
            .extend(drain_top_n(&mut not_saved_args, not_saved_n).rev());
        func_graph.stack.extend_from_slice(&saved_top);
        process_node(&func.node, func_graph, node_metas)?;
    }

    Ok(())
}

// --- Datadef (struct/enum) detection ---

/// Get the global binding index of a named module member
fn get_module_item_index(
    name: &str,
    module: &uiua::Module,
    pref: uiua::LookupPreference,
    uasm: &uiua::Assembly,
) -> Option<usize> {
    module.names.get_only(name, pref, uasm).map(|li| li.index)
}

/// Look up and process a box array of char arrays as strings
/// The array is looked up within a given module by name
fn iter_string_array_member(
    name: &str,
    module: &uiua::Module,
    uasm: &uiua::Assembly,
) -> Option<impl Iterator<Item = String>> {
    if let Some(const_index) =
        get_module_item_index(name, module, uiua::LookupPreference::Function, uasm)
        && let uiua::BindingKind::Const(Some(uiua::Value::Box(char_arrays))) =
            &uasm.bindings[const_index].kind
    {
        Some(char_arrays.elements().filter_map(|v| {
            if let uiua::Value::Char(string_arr) = v.as_ref() {
                Some(string_arr.elements().collect())
            } else {
                None
            }
        }))
    } else {
        None
    }
}

/// Returns a list of indices of ignored bindings (i.e. `New`, `NoInit`) alongside the struct
fn struct_from_module(
    name: &str,
    module: &uiua::Module,
    uasm: &uiua::Assembly,
) -> Option<(Struct, HashSet<usize>)> {
    let mut ignored_bindings: HashSet<usize> = HashSet::new();

    use uiua::LookupPreference::Function as FnLookup;
    if let Some(fields) = iter_string_array_member("Fields", module, uasm)
        && let Some(type_const_index) = get_module_item_index("t", module, FnLookup, uasm)
        // Extract box array from binding
        && let uiua::BindingKind::Const(Some(uiua::Value::Box(type_array))) =
            &uasm.bindings[type_const_index].kind
    {
        ignored_bindings.extend(
            ["New", "NoInit"]
                .into_iter()
                .filter_map(|name| get_module_item_index(name, module, FnLookup, uasm)),
        );
        let mut struct_def = Struct {
            name: name.into(),
            fields: Vec::new(),
        };
        for (field, elem_type) in fields.zip(type_array.elements()) {
            if let Some(field_fn_index) = get_module_item_index(&field, module, FnLookup, uasm) {
                ignored_bindings.insert(field_fn_index);
            }
            struct_def
                .fields
                .push((field, uiua::Type::from_spec(elem_type.as_ref()).unwrap()));
        }
        Some((struct_def, ignored_bindings))
    } else {
        None
    }
}

fn enum_from_module(
    name: &str,
    module: &uiua::Module,
    uasm: &uiua::Assembly,
) -> Option<(Enum, HashSet<usize>)> {
    let mut ignored_bindings: HashSet<usize> = HashSet::new();

    if let Some(variants) = iter_string_array_member("Variants", module, uasm) {
        let mut enum_def = Enum {
            name: name.into(),
            variants: Vec::new(),
        };
        for variant in variants {
            if let Some(variant_mod_index) =
                get_module_item_index(&variant, module, uiua::LookupPreference::Module, uasm)
                && let uiua::BindingKind::Module(variant_module) =
                    &uasm.bindings[variant_mod_index].kind
                && let Some((struct_def, ignored)) =
                    struct_from_module(&variant, variant_module, uasm)
            {
                ignored_bindings.extend(ignored);
                enum_def.variants.push(struct_def);
            }
        }
        Some((enum_def, ignored_bindings))
    } else {
        None
    }
}

/// Find modules meeting the conditions to be a data def or variant,
/// generate the appropriate struct and enum definitions, and place them in the IR
fn collect_structs_and_enums(uasm: &uiua::Assembly, uir: &mut Uir) -> HashSet<usize> {
    // Bindings are indexed with usize
    let mut ignored_bindings: HashSet<usize> = HashSet::new();

    for (exp_name, exp_index) in &*uasm.exports {
        if let uiua::BindingKind::Module(module) = &uasm.bindings[*exp_index].kind {
            if let Some((struct_def, ignored)) = struct_from_module(exp_name, module, uasm) {
                uir.structs.push(struct_def);
                ignored_bindings.extend(&ignored);
            } else if let Some((enum_def, ignored)) = enum_from_module(exp_name, module, uasm) {
                uir.enums.push(enum_def);
                ignored_bindings.extend(&ignored);
            }
        }
    }
    ignored_bindings
}
