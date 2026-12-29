use super::{AnalyzeContext, Error, ErrorKind, ValueInfo, types};
use crate::tir::Expr;
use ValueInfo as V;
use types::ArrayInfo as A;
use types::ScalarInfo as S;

#[expect(clippy::unnecessary_wraps)]
pub fn length(input_info: &ValueInfo, _ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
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
pub fn shape(input_info: &ValueInfo, _ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    Ok(V::from(match input_info {
        V::Scalar(_) => A::Known {
            element_type: V::BOOL,
            value: types::ArrayValue {
                shape: vec![0],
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
                    element_type: V::INT,
                    value: types::ArrayValue {
                        shape: vec![shape.len()],
                        data: shape,
                    },
                },
                None => A::Ranked {
                    element_type: V::INT,
                    shape: vec![Expr::from(shape.len())],
                },
            },
            _ => A::Ranked {
                element_type: V::INT,
                shape: vec![Expr::new_var()],
            },
        },
        V::Map(_) => todo!(),
        V::Struct(_) => todo!(),
        V::Enum(_) => todo!(),
    }))
}

pub fn range(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    Ok(V::from(match input_info {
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
                Some(val) if let Ok(val_usize) = usize::try_from(*val) => {
                    if *val < 1000 {
                        A::Known {
                            element_type: V::Scalar(S::Int(None, false)),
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
                        }
                    } else {
                        A::Ranked {
                            element_type: V::Scalar(S::Int(None, false)),
                            shape: vec![val_usize.into()],
                        }
                    }
                }
                _ => A::Ranked {
                    element_type: V::Scalar(S::Int(None, false)),
                    shape: vec![Expr::new_var()],
                },
            },
            _ => ctx.error(ErrorKind::ExpectedInteger("range", input_info.type_name()))?,
        },
        V::Array(array) => {
            let Some(sym_shape) = array.sym_shape() else {
                ctx.error(ErrorKind::Unranked("range"))?
            };
            if sym_shape.len() != 1 {
                ctx.error(ErrorKind::UnexpectedRank("range", sym_shape.len(), 1))?;
            }
            match array.element_type() {
                V::Scalar(S::Bool(_) | S::Int(_, false)) => {}
                _ => ctx.error(ErrorKind::ExpectedInteger("range", input_info.type_name()))?,
            }
            match &**array {
                A::Known {
                    element_type,
                    value,
                } => A::Ranked {
                    element_type: element_type.clone(),
                    shape: value
                        .data
                        .iter()
                        .map(|x| match x.scalar_type().unwrap() {
                            S::Bool(Some(b)) => isize::from(b),
                            S::Int(Some(int), false) => isize::try_from(int).unwrap(),
                            _ => unreachable!(),
                        })
                        .map(Expr::from)
                        .chain([value.data.len().into()])
                        .collect(),
                },
                A::Ranked {
                    element_type,
                    shape,
                } => match shape[0].as_const() {
                    Some(len) => A::Ranked {
                        element_type: element_type.clone(),
                        shape: (0..len)
                            .map(|_| Expr::new_var())
                            .chain([Expr::from(len)])
                            .collect(),
                    },
                    None => A::Unranked {
                        element_type: element_type.clone(),
                        shape_prefix: vec![Expr::new_var()],
                        shape_suffix: vec![Expr::new_var()],
                    },
                },
                _ => unreachable!(),
            }
        }
        V::Map(_) => todo!(),
        V::Struct(_) => todo!(),
        V::Enum(_) => todo!(),
    }))
}

pub fn first(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    match input_info {
        V::Scalar(_) => Ok(input_info.clone()),
        V::Array(array_info) => match &**array_info {
            A::Known {
                element_type,
                value,
            } => {
                if value.shape[0] == 0 {
                    ctx.error(ErrorKind::IndexOutOfBounds(0, 0))?
                } else {
                    Ok(if value.shape.len() == 1 {
                        value.data[0].clone()
                    } else {
                        V::from(A::Known {
                            element_type: element_type.clone(),
                            value: types::ArrayValue {
                                shape: value.shape[1..].to_vec(),
                                data: value.data[..value.shape[1..].iter().product()].to_vec(),
                            },
                        })
                    })
                }
            }
            A::Ranked {
                element_type,
                shape,
            } => {
                if let Some(0) = shape[0].as_const() {
                    ctx.error(ErrorKind::IndexOutOfBounds(0, 0))?
                } else {
                    Ok(if shape.len() == 1 {
                        element_type.clone()
                    } else {
                        V::from(A::Ranked {
                            element_type: element_type.clone(),
                            shape: shape[1..].to_vec(),
                        })
                    })
                }
            }
            A::Unranked { .. } => todo!(),
        },
        V::Map(_) => todo!(),
        V::Struct(_) => todo!(),
        V::Enum(_) => todo!(),
    }
}

pub fn row_annotator(
    func_name: &'static str,
    input_info: &ValueInfo,
    ctx: AnalyzeContext,
) -> Result<ValueInfo, Error> {
    Ok(match input_info {
        V::Scalar(_) => V::Scalar(S::Bool(Some(false))),
        V::Array(array) => match array.sym_shape().as_deref() {
            Some([len, ..]) => V::from(A::Ranked {
                element_type: V::INT,
                shape: vec![len.clone()],
            }),
            _ => ctx.error(ErrorKind::Unranked(func_name))?,
        },
        V::Map(_) => todo!(),
        V::Struct(_) => todo!(),
        V::Enum(_) => todo!(),
    })
}

pub fn rise(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    row_annotator("rise", input_info, ctx)
}

pub fn fall(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    row_annotator("fall", input_info, ctx)
}

pub fn classify(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    row_annotator("classify", input_info, ctx)
}

pub fn occurrences(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    row_annotator("occurrences", input_info, ctx)
}

// FIXME: Parts of the codebase can't accomodate rank-0 arrays right now
#[expect(clippy::unnecessary_wraps)]
pub fn r#box(input_info: &ValueInfo, _ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    Ok(V::from(A::Ranked {
        element_type: input_info.clone(),
        shape: Vec::new(),
    }))
}
