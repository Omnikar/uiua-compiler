use super::{AnalyzeContext, Error, ErrorKind, ValueInfo, types};
use crate::tir::Expr;
use ValueInfo as V;
use types::ArrayInfo as A;
use types::ScalarInfo as S;

#[expect(clippy::unnecessary_wraps)]
pub fn length(input_info: &ValueInfo, _ctx: AnalyzeContext) -> Result<V, Error> {
    Ok(V::Scalar(match input_info {
        V::Scalar(_) => S::Bool(Some(true)),
        V::Array(array) => match array.sym_shape().as_deref() {
            Some([len, ..]) if let Some(len) = len.as_const() => match len {
                0 | 1 => S::Bool(Some(len == 1)),
                2.. => S::Int(Some(len as i64), false),
                ..0 => panic!("Inferred a negative array length"),
            },
            _ => S::Int(None, false),
        },
        V::Map(_) => todo!(),
        V::Struct(_) => todo!(),
        V::Enum(_) => todo!(),
    }))
}

#[expect(clippy::unnecessary_wraps)]
pub fn shape(input_info: &ValueInfo, _ctx: AnalyzeContext) -> Result<V, Error> {
    Ok(V::Array(Box::new(match input_info {
        V::Scalar(_) => A::Known {
            element_type: V::Scalar(S::Bool(None)),
            value: types::ArrayValue {
                shape: Vec::new(),
                data: Vec::new(),
            },
        },
        V::Array(array) => match array.sym_shape().as_deref() {
            Some(shape) => match shape
                .iter()
                .map(|ax| {
                    ax.as_const()
                        .map(|ax| V::Scalar(S::Int(Some(ax as i64), false)))
                })
                .collect::<Option<Vec<_>>>()
            {
                Some(shape) => A::Known {
                    element_type: V::Scalar(S::Int(None, false)),
                    value: types::ArrayValue {
                        shape: vec![shape.len()],
                        data: shape,
                    },
                },
                None => todo!(),
            },
            _ => A::Ranked {
                element_type: V::Scalar(S::Int(None, false)),
                shape: vec![Expr::new_var()],
            },
        },
        V::Map(_) => todo!(),
        V::Struct(_) => todo!(),
        V::Enum(_) => todo!(),
    })))
}

pub fn range(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<V, Error> {
    Ok(V::Array(Box::new(match input_info {
        V::Scalar(scalar) => match scalar {
            S::Bool(val) => match val {
                Some(val) => A::Known {
                    element_type: V::Scalar(S::Bool(Some(false))),
                    value: types::ArrayValue {
                        shape: vec![usize::from(*val)],
                        data: if *val {
                            vec![V::Scalar(S::Bool(Some(false)))]
                        } else {
                            Vec::new()
                        },
                    },
                },
                None => A::Ranked {
                    element_type: V::Scalar(S::Bool(Some(false))),
                    shape: vec![Expr::new_var()],
                },
            },
            S::Int(val, false) => match val {
                Some(val) if let Ok(val_usize) = usize::try_from(*val) => A::Known {
                    element_type: V::Scalar(S::Bool(Some(false))),
                    value: types::ArrayValue {
                        shape: vec![val_usize],
                        data: match val {
                            0.. => (0..*val)
                                .into_iter()
                                .map(|i| V::Scalar(S::Int(Some(i), false)))
                                .collect(),
                            ..0 => (*val..0)
                                .into_iter()
                                .rev()
                                .map(|i| V::Scalar(S::Int(Some(i), false)))
                                .collect(),
                        },
                    },
                },
                _ => A::Ranked {
                    element_type: V::Scalar(S::Bool(Some(false))),
                    shape: vec![Expr::new_var()],
                },
            },
            _ => ctx.error(ErrorKind::ExpectedInteger("range", input_info.type_name()))?,
        },
        // TODO: Multidim range
        V::Array(array) => match &**array {
            A::Known { .. } => todo!(),
            A::Ranked { .. } => todo!(),
            A::Unranked { .. } => ctx.error(ErrorKind::Unranked("range"))?,
        },
        V::Map(_) => todo!(),
        V::Struct(_) => todo!(),
        V::Enum(_) => todo!(),
    })))
}
