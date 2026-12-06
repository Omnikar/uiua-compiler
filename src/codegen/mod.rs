mod stack_array;

mod array;
mod dyadic;
mod had;
mod monadic;

use std::fs;
use std::path::Path;
use tamago::{BaseType, ModuleBuilder, Type};

use array::make_transpose;
use dyadic::make_add;
use had::{make_had, make_had_typedef};
use monadic::{
    make_monadic_math, make_monadic_pervasive, make_negate, make_not, make_reciprocal, make_sign,
};

use crate::codegen::stack_array::make_stack_array;

pub(crate) fn codegen(_emit_object: bool, _output_path: Option<&Path>) -> Result<(), String> {
    let module_name = "ua";

    let rank = 2;

    let float = Type::base(BaseType::Float);

    let had = make_had(&float, rank);
    let monadic_pvs = [
        make_not(&float),
        make_sign(&float),
        make_negate(&float),
        make_reciprocal(&float),
        make_monadic_math("abs", "fabsf", &float),
        make_monadic_math("sqrt", "sqrtf", &float),
        make_monadic_math("exp", "expf", &float),
        make_monadic_math("sin", "sinf", &float),
        make_monadic_math("cos", "cosf", &float),
        make_monadic_math("tan", "tanf", &float),
        make_monadic_math("sinh", "sinhf", &float),
        make_monadic_math("cosh", "coshf", &float),
        make_monadic_math("tanh", "tanhf", &float),
        make_monadic_math("floor", "floorf", &float),
        make_monadic_math("ceil", "ceilf", &float),
        make_monadic_math("round", "roundf", &float),
        make_monadic_math("ln", "logf", &float),
        make_monadic_math("log2", "log2f", &float),
        make_monadic_math("log10", "log10f", &float),
        make_monadic_math("asin", "asinf", &float),
        make_monadic_math("acos", "acosf", &float),
        make_monadic_math("atan", "atanf", &float),
        make_monadic_math("asinh", "asinhf", &float),
        make_monadic_math("acosh", "acoshf", &float),
        make_monadic_math("atanh", "atanhf", &float),
    ];

    let mut m = ModuleBuilder::new(module_name)
        .header_include_system("stddef.h")
        .header_include_system("stdint.h")
        .header_include_system("math.h")
        .struct_(had)
        .typedef(make_had_typedef(&float, rank))
        .function(make_add(&float))
        .function(make_transpose(&float, rank))
        .typedef(make_stack_array(&float, &[3, 4]));

    for mon_pv in monadic_pvs {
        m = m
            .function(make_monadic_pervasive(&float, rank, &mon_pv))
            .function(mon_pv);
    }

    let m = m.build();

    fs::write(format!("{module_name}.h"), m.header())
        .map_err(|e| format!("failed writing {module_name}.h: {e}"))?;
    fs::write(format!("{module_name}.c"), m.source())
        .map_err(|e| format!("failed writing {module_name}.c: {e}"))?;
    Ok(())
}
