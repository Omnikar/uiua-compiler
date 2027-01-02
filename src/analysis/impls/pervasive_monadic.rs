#![expect(clippy::cast_possible_truncation)]

use super::{AnalyzeContext, Error, ErrorKind, ValueInfo, types};
use types::{NumFlags, ScalarInfo as S};

fn pervasive_monadic(
    input_info: &ValueInfo,
    scalar_func: impl Fn(types::ScalarInfo) -> Result<types::ScalarInfo, Error> + Clone,
) -> Result<ValueInfo, Error> {
    Ok(match input_info {
        ValueInfo::Scalar(scalar_info) => scalar_func(*scalar_info).map(ValueInfo::Scalar)?,
        ValueInfo::Array(array_info) => match &**array_info {
            types::ArrayInfo::Known {
                element_type,
                value,
            } => {
                // TODO: Size limit for pre-evaluation?
                let element_type = pervasive_monadic(element_type, scalar_func.clone())?;
                let value = types::ArrayValue {
                    shape: value.shape.clone(),
                    data: value
                        .data
                        .iter()
                        .map(|x| pervasive_monadic(x, scalar_func.clone()))
                        .collect::<Result<Vec<_>, _>>()?,
                };
                ValueInfo::from(types::ArrayInfo::Known {
                    element_type,
                    value,
                })
            }
            types::ArrayInfo::Ranked {
                element_type,
                shape,
            } => {
                let element_type = pervasive_monadic(element_type, scalar_func)?;
                ValueInfo::from(types::ArrayInfo::Ranked {
                    element_type,
                    shape: shape.clone(),
                })
            }
            types::ArrayInfo::Unranked {
                element_type,
                shape_prefix,
                shape_suffix,
            } => {
                let element_type = pervasive_monadic(element_type, scalar_func)?;
                ValueInfo::from(types::ArrayInfo::Unranked {
                    element_type,
                    shape_prefix: shape_prefix.clone(),
                    shape_suffix: shape_suffix.clone(),
                })
            }
        },
        ValueInfo::Map(map_info) => ValueInfo::from(types::MapInfo {
            key_type: map_info.key_type.clone(),
            value_type: pervasive_monadic(&map_info.value_type, scalar_func)?,
        }),
        _ => todo!(),
    })
}

fn float_func(
    input_info: &ValueInfo,
    ctx: AnalyzeContext,
    func: fn(f64) -> f64,
    flags_func: fn(NumFlags) -> NumFlags,
    error: impl Fn() -> ErrorKind,
) -> Result<ValueInfo, Error> {
    pervasive_monadic(input_info, |scalar| {
        Ok(match scalar {
            S::Bool(b) => {
                S::float_derive_flags(b.map(|b| func(f64::from(b))), flags_func(NumFlags::NONE))
            }
            S::Int(i, flags) => {
                S::float_derive_flags(S::int_to_float(i, flags).0.map(func), flags_func(flags))
            }
            S::Float(f, flags) => S::float_derive_flags(f.map(func), flags_func(flags)),
            S::Char(_) => ctx.error(error())?,
        })
    })
}

pub fn not(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    pervasive_monadic(input_info, |scalar| {
        Ok(match scalar {
            S::Bool(b) => S::Bool(b.map(|b| !b)),
            S::Int(i, flags) => {
                S::int_derive_flags(S::int_map_nfin(i, flags, |i| 1 - i), flags.neg())
            }
            S::Float(f, flags) => S::float_derive_flags(f.map(|f| 1.0 - f), flags.neg()),
            S::Char(_) => ctx.error(ErrorKind::ExpectedNumber("not", input_info.type_name()))?,
        })
    })
}

pub fn sign(input_info: &ValueInfo, _ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    pervasive_monadic(input_info, |scalar| {
        Ok(match scalar {
            S::Bool(_) => scalar,
            S::Int(i, flags) => S::int_derive_flags(
                S::int_map_nan(i, flags, i64::signum),
                flags.with_inf(false).with_neg_inf(false),
            ),
            S::Float(f, flags) => S::int_derive_flags(
                f.map(|f| {
                    if f == 0.0 {
                        0
                    } else if f.is_nan() {
                        i64::MIN
                    } else {
                        f.signum() as i64
                    }
                }),
                flags.with_inf(false).with_neg_inf(false),
            ),
            S::Char(c) => S::Int(
                c.map(|c| i64::from(c.is_uppercase()) - i64::from(c.is_lowercase())),
                NumFlags::NONE,
            ),
        })
    })
}

pub fn negate(input_info: &ValueInfo, _ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    pervasive_monadic(input_info, |scalar| {
        Ok(match scalar {
            S::Bool(b) => S::Int(b.map(|b| -i64::from(b)), NumFlags::NONE),
            S::Int(i, flags) => S::int_derive_flags(i.map(i64::wrapping_neg), flags.neg()),
            S::Float(f, flags) => S::float_derive_flags(f.map(|f| -f), flags.neg()),
            S::Char(c) => S::Char(c.map(|c| {
                if c.is_uppercase()
                    && let mut lower = c.to_lowercase()
                    && lower.len() == 1
                {
                    lower.next().unwrap()
                } else if c.is_lowercase()
                    && let mut upper = c.to_uppercase()
                    && upper.len() == 1
                {
                    upper.next().unwrap()
                } else {
                    c
                }
            })),
        })
    })
}

pub fn absolute_value(input_info: &ValueInfo, _ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    pervasive_monadic(input_info, |scalar| {
        Ok(match scalar {
            S::Bool(_) => scalar,
            S::Int(i, flags) => S::int_derive_flags(i.map(i64::wrapping_abs), flags.abs()),
            S::Float(f, flags) => S::float_derive_flags(f.map(f64::abs), flags.abs()),
            S::Char(c) => S::Char(c.map(|c| {
                let mut upper = c.to_uppercase();
                if upper.len() == 1 {
                    upper.next().unwrap()
                } else {
                    c
                }
            })),
        })
    })
}

pub fn floor(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    pervasive_monadic(input_info, |scalar| {
        Ok(match scalar {
            S::Bool(_) | S::Int(..) => scalar,
            S::Float(f, flags) => {
                let (i, flags) = S::float_to_int(f.map(f64::floor), flags);
                S::Int(i, flags)
            }
            S::Char(_) => ctx.error(ErrorKind::ExpectedNumber("floor", input_info.type_name()))?,
        })
    })
}

pub fn ceiling(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    pervasive_monadic(input_info, |scalar| {
        Ok(match scalar {
            S::Bool(_) | S::Int(..) => scalar,
            S::Float(f, flags) => {
                let (i, flags) = S::float_to_int(f.map(f64::ceil), flags);
                S::Int(i, flags)
            }
            S::Char(_) => {
                ctx.error(ErrorKind::ExpectedNumber("ceiling", input_info.type_name()))?
            }
        })
    })
}

pub fn round(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
    pervasive_monadic(input_info, |scalar| {
        Ok(match scalar {
            S::Bool(_) | S::Int(..) => scalar,
            S::Float(f, flags) => {
                let (i, flags) = S::float_to_int(f.map(f64::round), flags);
                S::Int(i, flags)
            }
            S::Char(_) => ctx.error(ErrorKind::ExpectedNumber("round", input_info.type_name()))?,
        })
    })
}

/// Define analyses for functions that always expect numerical inputs
/// and always produce floating-point outputs
macro_rules! float_funcs {
    ($($name:ident, $name_str:literal, $func:expr, $flags_func:expr;)*) => {
        $(
            pub fn $name(input_info: &ValueInfo, ctx: AnalyzeContext) -> Result<ValueInfo, Error> {
                float_func(
                    input_info,
                    ctx,
                    $func,
                    $flags_func,
                    || ErrorKind::ExpectedNumber($name_str, input_info.type_name()),
                )
            }
        )*
    };
}

float_funcs! {
    reciprocal, "reciprocal", f64::recip, |fl| fl.with_inf(true).with_neg_inf(true);
    sqrt, "square root", f64::sqrt, |fl| fl.with_neg_inf(false).with_nan(true);
    exponential, "exponential", f64::exp, |fl| fl.with_neg_inf(false);
    sine, "sine", f64::sin, |fl| NumFlags::new().with_inf(false).with_neg_inf(false).with_nan(!fl.finite());
    cos, "cosine", f64::cos, |fl| NumFlags::new().with_inf(false).with_neg_inf(false).with_nan(!fl.finite());
    tan, "tangent", f64::tan, |fl| NumFlags::new().with_inf(false).with_neg_inf(false).with_nan(!fl.finite());
    sinh, "hyperbolic sine", f64::sinh, |fl| fl;
    cosh, "hyperbolic cosine", f64::cosh, |fl| fl.with_inf(fl.neg_inf() || fl.inf()).with_neg_inf(false);
    tanh, "hyperbolic tangent", f64::tanh, |fl| fl.with_inf(false).with_neg_inf(false);

    ln, "natural logarithm", f64::ln, |fl| fl.with_neg_inf(true).with_nan(true);
    log2, "base-2 logarithm", f64::log2, |fl| fl.with_neg_inf(true).with_nan(true);
    log10, "base-10 logarithm", f64::log10, |fl| fl.with_neg_inf(true).with_nan(true);
    asin, "inverse sine", f64::asin, |_| NumFlags::new().with_nan(true);
    acos, "inverse cosine", f64::acos, |_| NumFlags::new().with_nan(true);
    atan, "inverse tangent", f64::atan, |fl| fl.with_inf(false).with_neg_inf(false);
    asinh, "inverse hyperbolic sine", f64::asinh, |fl| fl;
    acosh, "inverse hyperbolic cosine", f64::acosh, |fl| fl.with_neg_inf(false).with_nan(true);
    atanh, "inverse hyperbolic tangent", f64::atanh, |_| NumFlags::ANY;
}
