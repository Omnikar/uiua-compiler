use itertools::Itertools;
use serde_with::{DeserializeFromStr, SerializeDisplay};
use std::collections::HashMap;
use std::ops::{Add, Mul, Sub};
use std::rc::Rc;

/// A multivariate polynomial of arbitrarily many variables, used to track relations between array axes of unknown length
///
/// The polynomial is represented as a hashmap from exponent values to coefficients. For example, an entry of `[1, 2] -> 3` represents the term `3x₀x₁²` in the polynomial.
/// No stored coefficients should be zero, and no exponent lists should have trailing zeros.
#[expect(
    clippy::unsafe_derive_deserialize,
    reason = "We are deriving from the FromStr implementation, so `unsafe` is not an issue. This seems to be a false positive on Clippy's end."
)]
#[derive(Clone, Debug, PartialEq, Eq, SerializeDisplay, DeserializeFromStr)]
pub struct Expr {
    terms: Rc<HashMap<Rc<[u32]>, isize>>,
}

impl Expr {
    /// Create a new variable that has never been created before
    pub fn new_var() -> Self {
        thread_local! {
            static NVARS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }

        let nvars = NVARS.get();
        let var = Self::var_with_idx(nvars);
        NVARS.set(nvars + 1);
        var
    }

    fn var_with_idx(idx: usize) -> Self {
        let mut exponents = vec![0; idx];
        exponents.push(1);
        Self {
            terms: Rc::new(HashMap::from([(exponents.into(), 1)])),
        }
    }

    /// If this expression has only a constant term, return it
    pub fn as_const(&self) -> Option<isize> {
        debug_assert!(self.terms.values().all(|coef| *coef != 0));
        match self.terms.get(&[] as &[u32]) {
            None if self.terms.is_empty() => Some(0),
            Some(coef) if self.terms.len() == 1 => Some(*coef),
            _ => None,
        }
    }

    /// If this expression is a single variable with coefficient 1, return its variable index
    pub fn as_single_var(&self) -> Option<usize> {
        debug_assert!(self.terms.values().all(|coef| *coef != 0));
        if self.terms.len() != 1 {
            return None;
        }
        let (exps, &coef) = self.terms.iter().next().unwrap();
        if coef != 1 {
            return None;
        }
        let mut idx = None;
        for (exp_i, &exp) in exps.iter().enumerate() {
            if exp == 0 {
            } else if exp == 1 {
                if idx.is_some() {
                    return None;
                }
                idx = Some(exp_i);
            } else {
                return None;
            }
        }
        idx
    }

    /// Plug values into this expression to create a new expression
    ///
    /// Substitutions for each variable are read from the corresponding `Expr` in
    /// `subst_cache`. If a variable is not found, a new variable is created to
    /// substitute for it, and the new variable is added to `subst_cache` to be used
    /// for further substitutions.
    ///
    /// For example, consider the expression `x₀ + x₁`. Suppose this is instantiated with
    /// a `subst_cache` containing the entry `(1, 5)`, indicating to replace `x₁` with the
    /// expression `5`. The resulting expression would look something like `x₂ + 5`, and
    /// `subst_cache` will be left containing both `(1, 5)` and `(0, x₂)`. Thus, if
    /// `subst_cache` is reused for future calls to `instantiate_vars`, they will also
    /// replace `x₀` with `x₂` instead of creating a new variable each time.
    pub fn instantiate_vars(&self, subst_cache: &mut HashMap<usize, Expr>) -> Self {
        self.terms
            .iter()
            .map(|(exps, &coef)| {
                coef * exps
                    .iter()
                    .enumerate()
                    .filter(|&(_, &exp)| exp != 0)
                    .map(|(exp_i, &exp)| {
                        subst_cache
                            .entry(exp_i)
                            .or_insert_with(Expr::new_var)
                            .pow(exp)
                    })
                    .product::<Expr>()
            })
            .sum::<Expr>()
    }
}

impl From<isize> for Expr {
    fn from(value: isize) -> Self {
        Self {
            terms: Rc::new(if value == 0 {
                [].into()
            } else {
                [([].into(), value)].into()
            }),
        }
    }
}
impl From<usize> for Expr {
    fn from(value: usize) -> Self {
        Self {
            terms: Rc::new(if value == 0 {
                [].into()
            } else {
                [([].into(), value.try_into().unwrap())].into()
            }),
        }
    }
}

impl Add for Expr {
    type Output = Self;
    fn add(mut self, rhs: Self) -> Self::Output {
        let self_terms = Rc::make_mut(&mut self.terms);
        let mut rhs_terms = Rc::unwrap_or_clone(rhs.terms);
        self_terms.retain(|exps, coef| {
            *coef += rhs_terms.remove(exps).unwrap_or(0);
            *coef != 0
        });
        self_terms.extend(rhs_terms);
        self
    }
}
impl Sub for Expr {
    type Output = Self;
    fn sub(mut self, rhs: Self) -> Self::Output {
        let self_terms = Rc::make_mut(&mut self.terms);
        let mut rhs_terms = Rc::unwrap_or_clone(rhs.terms);
        self_terms.retain(|exps, coef| {
            *coef -= rhs_terms.remove(exps).unwrap_or(0);
            *coef != 0
        });
        self_terms.extend(rhs_terms);
        self
    }
}
impl Mul for Expr {
    type Output = Self;
    fn mul(self, rhs: Self) -> Self::Output {
        Self {
            terms: Rc::new(
                Rc::unwrap_or_clone(self.terms)
                    .into_iter()
                    .cartesian_product(rhs.terms.iter())
                    .map(|((lexps, lcoef), (rexps, rcoef))| {
                        (
                            lexps
                                .iter()
                                .copied()
                                .zip_longest(rexps.iter().copied())
                                .map(itertools::EitherOrBoth::or_default)
                                .map(|(l, r)| l + r)
                                .collect::<Rc<[_]>>(),
                            lcoef * *rcoef,
                        )
                    })
                    .fold(HashMap::new(), |mut map, (exps, coef)| {
                        *map.entry(exps).or_default() += coef;
                        map
                    }),
            ),
        }
    }
}
impl Mul<isize> for Expr {
    type Output = Self;
    fn mul(mut self, rhs: isize) -> Self::Output {
        for coef in Rc::make_mut(&mut self.terms).values_mut() {
            *coef *= rhs;
        }
        self
    }
}
impl Mul<Expr> for isize {
    type Output = Expr;
    fn mul(self, rhs: Expr) -> Self::Output {
        rhs * self
    }
}
impl std::iter::Sum for Expr {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(0isize.into(), |x, y| x + y)
    }
}
impl std::iter::Product for Expr {
    fn product<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(1isize.into(), |x, y| x * y)
    }
}
impl Expr {
    pub fn pow(&self, n: u32) -> Self {
        std::iter::repeat_n(self.clone(), n as usize).product()
    }
}

impl std::fmt::Display for Expr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = self
            .terms
            .iter()
            .map(|(exps, coef)| {
                let vars = exps
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &p)| {
                        if p == 0 {
                            None
                        } else if p == 1 {
                            Some(format!("x{}", encode_num(i, &SUBSCRIPT_CHARS)))
                        } else {
                            Some(format!(
                                "x{}{}",
                                encode_num(i, &SUBSCRIPT_CHARS),
                                encode_num(p as usize, &SUPERSCRIPT_CHARS)
                            ))
                        }
                    })
                    .join("");
                if *coef > 1 {
                    format!("{coef}{vars}")
                } else {
                    vars
                }
            })
            .join(" + ");
        write!(f, "{s}")
    }
}

#[derive(thiserror::Error, Debug)]
#[error("Syntax error in polynomial expression")]
pub struct SyntaxError;
impl std::str::FromStr for Expr {
    type Err = SyntaxError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.split('+')
            .map(|term| {
                let (coef, term) = term.trim().split_once('x').unwrap_or((term, ""));
                let coef: isize = if coef.is_empty() {
                    1
                } else {
                    coef.parse().map_err(|_| SyntaxError)?
                };
                if term.is_empty() {
                    return Ok(coef.into());
                }
                Ok(coef
                    * term
                        .split('x')
                        .map(|sub_sup| {
                            let split_idx = sub_sup.match_indices(SUPERSCRIPT_CHARS).next();
                            Ok(match split_idx {
                                Some((split_idx, _)) => {
                                    let (sub, sup) = sub_sup.split_at(split_idx);
                                    (
                                        decode_num(sub, &SUBSCRIPT_CHARS)?,
                                        decode_num(sup, &SUPERSCRIPT_CHARS)?,
                                    )
                                }
                                None => (decode_num(sub_sup, &SUBSCRIPT_CHARS)?, 1),
                            })
                        })
                        .map(|x| {
                            x.map(|(sub, sup)| Expr::var_with_idx(sub).pow(sup.try_into().unwrap()))
                        })
                        .product::<Result<Expr, _>>()?)
            })
            .sum::<Result<Expr, _>>()
    }
}

const SUBSCRIPT_CHARS: [char; 10] = ['₀', '₁', '₂', '₃', '₄', '₅', '₆', '₇', '₈', '₉'];
const SUPERSCRIPT_CHARS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
fn encode_num(num: usize, chars: &[char; 10]) -> String {
    num.to_string()
        .chars()
        .map(|c| chars[c.to_digit(10).unwrap() as usize])
        .collect()
}
fn decode_num(s: &str, chars: &[char; 10]) -> Result<usize, SyntaxError> {
    s.chars()
        .map(|c| chars.binary_search(&c).ok())
        .rev()
        .enumerate()
        .map(|(i, x)| x.map(|x| x * 10usize.pow(u32::try_from(i).unwrap())))
        .sum::<Option<usize>>()
        .ok_or(SyntaxError)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_substitution() {
        let x0 = Expr::new_var();
        let x1 = Expr::new_var();
        let x2 = Expr::new_var();

        let x0_squared = x0.pow(2);
        let x1_plus_x2 = x1 + x2;
        let result = x0_squared.instantiate_vars(&mut [(0, x1_plus_x2)].into());

        // (x₁ + x₂)² = x₁² + x₂² + 2x₁x₂
        assert_eq!(result.terms[&[0u32, 2] as &[u32]], 1);
        assert_eq!(result.terms[&[0u32, 0, 2] as &[u32]], 1);
        assert_eq!(result.terms[&[0u32, 1, 1] as &[u32]], 2);
    }

    #[test]
    fn test_substitution_exp_handling() {
        let x0 = Expr::new_var();
        let x1 = Expr::new_var();
        let x2 = Expr::new_var();

        let x2_squared = x2.pow(2);
        let x0_plus_x1 = x0 + x1;
        let result = x2_squared.instantiate_vars(&mut [(2, x0_plus_x1)].into());

        // (x₀ + x₁)² = x₀² + x₁² + 2x₀x₁
        assert_eq!(result.terms[&[2u32] as &[u32]], 1);
        assert_eq!(result.terms[&[0u32, 2] as &[u32]], 1);
        assert_eq!(result.terms[&[1u32, 1] as &[u32]], 2);
    }
}
