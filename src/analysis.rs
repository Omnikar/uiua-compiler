pub mod error;
mod impls;

use derive_more::From;
use elsa::map::FrozenMap;
use itertools::Itertools;
use petgraph::visit::EdgeRef;
use std::borrow::Borrow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::generic_ir::{FunctionNode, Graph, NodeIndex};
use crate::tir::types::NumFlags;
use crate::tir::{self, Tir, ValueInfo, types};
use crate::uir::{self, Uir};
use error::{ErrorKind, FancyError};

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("{0}")]
    FancyError(Box<FancyError>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, From)]
struct UirValue {
    node_idx: NodeIndex,
    out_i: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, From)]
struct TirValue {
    node_idx: NodeIndex,
    out_i: usize,
}

/// Responsible for managing the translation of UIR to TIR
#[derive(Clone)]
struct FunctionTranslator<'ctx> {
    uir: &'ctx Uir,
    uir_func: &'ctx uir::Function,
    tir: &'ctx RefCell<Tir>,
    tir_graph: RefCell<Graph<tir::Node>>,
    value_map: RefCell<HashMap<UirValue, TirValue>>,
    info_map: FrozenMap<NodeIndex, tir::NodeMeta>,
    span_map: RefCell<HashMap<NodeIndex, usize>>,
    func_input_spans: Vec<&'ctx uiua::Span>,
}

impl FunctionTranslator<'_> {
    fn add_node<const N_OUTPUTS: usize>(
        &self,
        node: tir::Node,
        info: impl Into<tir::NodeMeta>,
        inputs: impl IntoIterator<Item = TirValue>,
    ) -> [(TirValue, &ValueInfo); N_OUTPUTS] {
        self.add_node_dyn(node, info, inputs, N_OUTPUTS)
            .try_into()
            .unwrap()
    }

    fn add_node_dyn(
        &self,
        node: tir::Node,
        info: impl Into<tir::NodeMeta>,
        inputs: impl IntoIterator<Item = TirValue>,
        n_outputs: usize,
    ) -> Vec<(TirValue, &ValueInfo)> {
        let mut graph = self.tir_graph.borrow_mut();
        let node_idx = graph.add_node(node);
        self.info_map.insert(node_idx, info.into());
        for (in_i, input) in inputs.into_iter().enumerate() {
            graph.add_edge(node_idx, input.node_idx, (input.out_i, in_i));
        }
        (0..n_outputs)
            .map(|out_i| TirValue { node_idx, out_i })
            .map(|val| (val, &self.info_map[&val.node_idx][val.out_i]))
            .collect()
    }

    fn associate(&self, from: impl Into<UirValue>, to: impl Into<TirValue>) {
        let from = from.into();
        let to = to.into();
        self.value_map.borrow_mut().insert(from, to);

        let span = self.uir_func.spans[&from.node_idx];
        self.span_map.borrow_mut().insert(to.node_idx, span);
    }

    fn infos<const N: usize>(&self, values: [TirValue; N]) -> [&ValueInfo; N] {
        values.map(|val| &self.info_map[&val.node_idx][val.out_i])
    }

    fn infos_dyn(
        &self,
        values: impl IntoIterator<Item = impl Borrow<TirValue>>,
    ) -> impl Iterator<Item = &ValueInfo> {
        values.into_iter().map(|val| {
            let val = val.borrow();
            &self.info_map[&val.node_idx][val.out_i]
        })
    }

    fn get_uir_span(&self, uir_value: UirValue) -> &uiua::Span {
        if self.uir_func.graph[uir_value.node_idx] == uir::Node::Input {
            self.func_input_spans[uir_value.out_i]
        } else {
            &self.uir.spans[self
                .uir_func
                .spans
                .get(&uir_value.node_idx)
                .copied()
                .unwrap_or(0)]
        }
    }
}

#[derive(Clone, Copy)]
struct AnalyzeContext<'ctx> {
    span: &'ctx uiua::Span,
    input_spans: &'ctx [&'ctx uiua::Span],
    tr: &'ctx FunctionTranslator<'ctx>,
}

impl AnalyzeContext<'_> {
    fn make_error(&self, kind: ErrorKind) -> Error {
        Error::FancyError(Box::new(FancyError {
            files: Rc::clone(&self.tr.uir.files),
            string_inputs: Rc::clone(&self.tr.uir.string_inputs),
            span: self.span.clone(),
            input_spans: self.input_spans.iter().map(|&x| x.clone()).collect(),
            call_spans: Vec::new(),
            kind,
        }))
    }
    fn error<T>(&self, kind: ErrorKind) -> Result<T, Error> {
        Err(self.make_error(kind))
    }
}

pub fn construct_tir(uir: &uir::Uir) -> Result<tir::Tir, Error> {
    let mut tir = RefCell::new(tir::Tir {
        structs: Vec::new(),
        enums: Vec::new(),
        bindings: Vec::new(),
        main: None,
        spans: uir.spans.clone(),
        files: uir.files.clone(),
        string_inputs: uir.string_inputs.clone(),
    });

    if let Some((uir_main, span)) = &uir.main {
        let main = monomorphize_and_analyze(uir_main, &[], uir, &tir, [])?;
        tir.get_mut().main = Some((main, *span));
    }

    Ok(tir.into_inner())
}

fn monomorphize_and_analyze<'ctx>(
    uir_func: &uir::Function,
    inputs: impl Into<Vec<ValueInfo>>,
    uir: &Uir,
    tir: &RefCell<Tir>,
    func_input_spans: impl Into<Vec<&'ctx uiua::Span>>,
) -> Result<tir::Function, Error> {
    let inputs = inputs.into();

    let mut graph = Graph::new();
    let input_idx = graph.add_node(tir::Node::Input);
    let mut value_map = HashMap::new();
    for i in 0..inputs.len() {
        value_map.insert(
            UirValue {
                node_idx: input_idx,
                out_i: i,
            },
            TirValue {
                node_idx: input_idx,
                out_i: i,
            },
        );
    }
    let info_map = FrozenMap::new();
    info_map.insert(input_idx, inputs.clone());

    let translation = FunctionTranslator {
        uir,
        uir_func,
        tir,
        tir_graph: RefCell::new(graph),
        value_map: RefCell::new(value_map),
        info_map,
        span_map: RefCell::new(HashMap::new()),
        func_input_spans: func_input_spans.into(),
    };

    for node_idx in uir_func.graph.node_indices() {
        translate_node(node_idx, &translation)?;
    }

    let graph = translation.tir_graph.into_inner();
    let info_map = translation.info_map;

    let output_idx = graph
        .node_indices()
        .find(|&idx| graph[idx].is_output())
        .unwrap();
    let outputs = graph
        .edges(output_idx)
        .sorted_by_key(|e| e.weight().1)
        .map(|e| info_map[&e.target()][e.weight().0].clone())
        .collect_vec();

    Ok(tir::Function {
        meta: tir::FunctionMeta { inputs, outputs },
        graph,
        input_idx,
        output_idx,
        node_metas: info_map.into_map(),
        spans: translation.span_map.into_inner(),
    })
}

fn translate_node(uir_node_idx: NodeIndex, tr: &FunctionTranslator) -> Result<(), Error> {
    let uir_node = &tr.uir_func.graph[uir_node_idx];
    let span = &tr.uir.spans[tr.uir_func.spans.get(&uir_node_idx).copied().unwrap_or(0)];

    let (inputs, input_spans): (Vec<_>, Vec<_>) = tr
        .uir_func
        .graph
        .edges(uir_node_idx)
        .sorted_by_key(|e| e.weight().1)
        .map(|e| {
            let uir_value = UirValue {
                node_idx: e.target(),
                out_i: e.weight().0,
            };
            (
                tr.value_map.borrow()[&uir_value],
                tr.get_uir_span(uir_value),
            )
        })
        .unzip();

    let ctx = AnalyzeContext {
        span,
        input_spans: &input_spans,
        tr,
    };

    match uir_node {
        uir::Node::Input => {
            // Input node is expected to already exist by this point; do nothing
        }
        uir::Node::Output => {
            let [] = tr.add_node(tir::Node::Output, [], inputs);
        }
        uir::Node::Constant(value) => {
            let value_info = match tir::ValueInfo::try_from(value) {
                Ok(v) => v,
                Err(err) => ctx.error(ErrorKind::UiuaValue(err))?,
            };
            let [(value, _)] =
                tr.add_node(tir::Node::Constant(value_info.clone()), [value_info], []);
            tr.associate((uir_node_idx, 0), value);
        }
        uir::Node::Call(uiua_func) => {
            impls::translate_function_call(uiua_func, &inputs, ctx, uir_node_idx, tr)?;
        }
        uir::Node::FuncPrim(prim) if let Some(impl_fn) = impls::monadic_prim(*prim) => {
            let mut input = inputs[0];
            let [input_info] = tr.infos([input]);
            let output_info = impl_fn(input_info, ctx)?;
            if let Some(input_scalar) = input_info.scalar_type().map(types::ScalarInfo::erase_known)
                && let Some(output_scalar) = output_info
                    .scalar_type()
                    .map(types::ScalarInfo::erase_known)
                && let ScalarTypeMatch::Matching(Side::Left, ..) =
                    try_match_scalar_types(input_scalar, output_scalar)
            {
                let mut cast_output_info = input_info.clone();
                cast_output_info.upcast_scalars(output_scalar);
                let [(cast_out, _)] = tr.add_node(
                    tir::Node::TirOp(tir::TirOp::CastNum {
                        from: input_scalar,
                        to: output_scalar,
                    }),
                    [cast_output_info],
                    [input],
                );
                input = cast_out;
            }
            let [(output, _)] =
                tr.add_node(tir::Node::FuncPrim(prim.into()), [output_info], [input]);
            tr.associate((uir_node_idx, 0), output);
        }
        uir::Node::FuncPrim(prim) if let Some(impl_fn) = impls::dyadic_prim(*prim) => {
            let [lhs, rhs] = inputs.try_into().unwrap();
            let output = impl_fn(lhs, rhs, tr, ctx)?;
            tr.associate((uir_node_idx, 0), output);
        }
        _ => todo!("{uir_node:?}"),
    }

    Ok(())
}

#[derive(thiserror::Error, Debug, Clone, Copy)]
pub enum UiuaValueError {
    #[error("Could not infer array type")]
    NoArrayType,
}

impl TryFrom<&uiua::Value> for ValueInfo {
    type Error = UiuaValueError;
    fn try_from(value: &uiua::Value) -> Result<Self, Self::Error> {
        Ok(if value.rank() == 0 {
            Self::Scalar(match value {
                uiua::Value::Byte(array) => match *array.elements().next().unwrap() {
                    b @ (0 | 1) => types::ScalarInfo::Bool(Some(b != 0)),
                    i => types::ScalarInfo::Int(Some(i.into()), NumFlags::NONE),
                },
                uiua::Value::Num(array) => match *array.elements().next().unwrap() {
                    b @ (0.0 | 1.0) => types::ScalarInfo::Bool(Some(b != 0.0)),
                    f => {
                        if f.fract() == 0.0 && f.is_finite() && f.abs() < 2.0f64.powi(53) {
                            #[expect(clippy::cast_possible_truncation)]
                            types::ScalarInfo::Int(Some(f as i64), NumFlags::NONE)
                        } else if f == f64::INFINITY {
                            types::ScalarInfo::Int(Some(i64::MAX), NumFlags::INF)
                        } else if f == f64::NEG_INFINITY {
                            types::ScalarInfo::Int(Some(i64::MIN + 1), NumFlags::NEG_INF)
                        } else if f.is_nan() {
                            types::ScalarInfo::Int(Some(i64::MIN), NumFlags::NAN)
                        } else {
                            types::ScalarInfo::Float(Some(f), f.into())
                        }
                    }
                },
                uiua::Value::Char(array) => {
                    types::ScalarInfo::Char(Some(*array.elements().next().unwrap()))
                }
                uiua::Value::Box(array) => {
                    let val = array.elements().next().unwrap();
                    return Self::try_from(&val.0);
                }
                uiua::Value::Complex(_array) => {
                    unimplemented!("Complex numbers are currently not supported")
                }
            })
        } else {
            let shape = value.shape.iter().copied().collect_vec();
            let data = value
                .elements()
                .map(Self::try_from)
                .collect::<Result<Vec<_>, _>>()?;

            let element_type = match data
                .iter()
                .cloned()
                .map(Some)
                .reduce(|x, y| x?.supertype(&y?))
                .flatten()
            {
                Some(typ) => typ,
                None => ValueInfo::Scalar(match value {
                    uiua::Value::Byte(_) | uiua::Value::Num(_) => {
                        types::ScalarInfo::Bool(Some(false))
                    }
                    uiua::Value::Char(_) => types::ScalarInfo::Char(Some(0 as char)),
                    uiua::Value::Box(_) => return Err(UiuaValueError::NoArrayType),
                    uiua::Value::Complex(_) => {
                        unimplemented!("Complex numbers are currently not supported")
                    }
                }),
            };
            let mut val = Self::from(types::ArrayInfo::Known {
                element_type,
                value: types::ArrayValue { shape, data },
            });
            if let Some(scalar_type) = val.scalar_type() {
                val.upcast_scalars(scalar_type);
            }
            val
        })
    }
}
impl TryFrom<uiua::Value> for ValueInfo {
    type Error = UiuaValueError;
    fn try_from(value: uiua::Value) -> Result<Self, Self::Error> {
        Self::try_from(&value)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}
impl Side {
    fn select<T>(self, lhs: T, rhs: T) -> T {
        match self {
            Self::Left => lhs,
            Self::Right => rhs,
        }
    }

    fn place_first<T>(self, lhs: T, rhs: T) -> (T, T) {
        match self {
            Self::Left => (lhs, rhs),
            Self::Right => (rhs, lhs),
        }
    }
}
enum ScalarTypeMatch {
    Identical,
    Matching(Side, types::ScalarInfo, types::ScalarInfo),
    Mismatched,
}
fn try_match_scalar_types(lhs: types::ScalarInfo, rhs: types::ScalarInfo) -> ScalarTypeMatch {
    use ScalarTypeMatch as Stm;
    use Side::{Left, Right};
    use types::ScalarInfo as S;
    match (lhs, rhs) {
        (S::Bool(_), S::Bool(_))
        | (S::Int(..), S::Int(..))
        | (S::Float(..), S::Float(..))
        | (S::Char(_), S::Char(_)) => Stm::Identical,
        (S::Bool(l), S::Int(..)) => {
            Stm::Matching(Left, S::Bool(l), S::Int(l.map(i64::from), NumFlags::NONE))
        }
        (S::Bool(l), S::Float(..)) => {
            Stm::Matching(Left, S::Bool(l), S::Float(l.map(f64::from), NumFlags::NONE))
        }
        (S::Int(..), S::Bool(r)) => {
            Stm::Matching(Right, S::Bool(r), S::Int(r.map(i64::from), NumFlags::NONE))
        }
        (S::Int(l, flags), S::Float(..)) => Stm::Matching(
            Left,
            S::Int(l, flags),
            S::Float(S::int_to_float(l, flags).0, flags),
        ),
        (S::Float(..), S::Bool(r)) => Stm::Matching(
            Right,
            S::Bool(r),
            S::Float(r.map(f64::from), NumFlags::NONE),
        ),
        (S::Float(..), S::Int(r, flags)) => Stm::Matching(
            Right,
            S::Int(r, flags),
            S::Float(S::int_to_float(r, flags).0, flags),
        ),
        _ => Stm::Mismatched,
    }
}

/// Attempt to insert casts to match scalar types
fn try_match_types<'a>(
    func_name: &'static str,
    (lhs, lhs_info): (&mut TirValue, &mut &'a ValueInfo),
    (rhs, rhs_info): (&mut TirValue, &mut &'a ValueInfo),
    tr: &'a FunctionTranslator,
    ctx: AnalyzeContext,
) -> Result<(), Error> {
    use ValueInfo as V;
    match (*lhs_info, *rhs_info) {
        (V::Scalar(l), V::Scalar(r)) => match try_match_scalar_types(*l, *r) {
            ScalarTypeMatch::Identical => return Ok(()),
            ScalarTypeMatch::Matching(side, from, to) => {
                let (val, val_info) = side.select((lhs, lhs_info), (rhs, rhs_info));
                [(*val, *val_info)] = tr.add_node(
                    tir::TirOp::CastNum { from, to }.into(),
                    [V::Scalar(to)],
                    [*val],
                );
            }
            ScalarTypeMatch::Mismatched => ctx.error(ErrorKind::IncompatibleTypes(
                func_name,
                l.type_name().into(),
                r.type_name().into(),
            ))?,
        },
        (V::Scalar(scalar), V::Array(array)) => {
            let Some(array_scalar_type) = array.scalar_type() else {
                ctx.error(ErrorKind::IncompatibleTypes(
                    func_name,
                    scalar.type_name().into(),
                    array.type_name(),
                ))?
            };
            match try_match_scalar_types(*scalar, array_scalar_type) {
                ScalarTypeMatch::Identical => return Ok(()),
                ScalarTypeMatch::Matching(side, from, to) => match side {
                    Side::Left => {
                        [(*lhs, *lhs_info)] = tr.add_node(
                            tir::TirOp::CastNum { from, to }.into(),
                            [V::Scalar(to)],
                            [*lhs],
                        );
                    }
                    Side::Right => {
                        let mut new_info = rhs_info.clone();
                        new_info.upcast_scalars(to);
                        [(*rhs, *rhs_info)] = tr.add_node(
                            tir::TirOp::CastNum { from, to }.into(),
                            [new_info],
                            [*rhs],
                        );
                    }
                },
                ScalarTypeMatch::Mismatched => ctx.error(ErrorKind::IncompatibleTypes(
                    func_name,
                    scalar.type_name().into(),
                    array.type_name(),
                ))?,
            }
        }
        (V::Array(_), V::Scalar(_)) => {
            let mut ctx = ctx;
            let mut new_input_spans = ctx.input_spans.to_vec();
            new_input_spans.reverse();
            ctx.input_spans = &new_input_spans;
            try_match_types(func_name, (rhs, rhs_info), (lhs, lhs_info), tr, ctx)?;
        }
        (V::Array(l), V::Array(r)) => {
            let Some((lhs_scalar_type, rhs_scalar_type)) = l.scalar_type().zip(r.scalar_type())
            else {
                ctx.error(ErrorKind::IncompatibleTypes(
                    func_name,
                    l.type_name(),
                    r.type_name(),
                ))?
            };
            match try_match_scalar_types(lhs_scalar_type, rhs_scalar_type) {
                ScalarTypeMatch::Identical => return Ok(()),
                ScalarTypeMatch::Matching(side, from, to) => {
                    let (val, val_info) = side.select((lhs, lhs_info), (rhs, rhs_info));
                    let mut new_val_info = val_info.clone();
                    new_val_info.upcast_scalars(to);
                    [(*val, *val_info)] = tr.add_node(
                        tir::TirOp::CastNum { from, to }.into(),
                        [new_val_info],
                        [*val],
                    );
                }
                ScalarTypeMatch::Mismatched => ctx.error(ErrorKind::IncompatibleTypes(
                    func_name,
                    l.type_name(),
                    r.type_name(),
                ))?,
            }
        }
        _ => todo!(),
    }
    Ok(())
}

impl ValueInfo {
    pub fn upcast_scalars(&mut self, scalar_type: types::ScalarInfo) {
        use ScalarTypeMatch as Stm;
        match self {
            ValueInfo::Scalar(scalar) => {
                if let Stm::Matching(Side::Left, _, to) =
                    try_match_scalar_types(*scalar, scalar_type)
                {
                    *scalar = to;
                }
            }
            ValueInfo::Array(array) => match Rc::make_mut(array) {
                types::ArrayInfo::Known {
                    element_type,
                    value,
                } => {
                    element_type.upcast_scalars(scalar_type);
                    value
                        .data
                        .iter_mut()
                        .for_each(|x| x.upcast_scalars(scalar_type));
                }
                types::ArrayInfo::Ranked { element_type, .. }
                | types::ArrayInfo::Unranked { element_type, .. } => {
                    element_type.upcast_scalars(scalar_type);
                }
            },
            ValueInfo::Map(map) => {
                Rc::make_mut(map).value_type.upcast_scalars(scalar_type);
            }
            _ => panic!("Compiler attempted invalid scalar upcast"),
        }
    }
}
