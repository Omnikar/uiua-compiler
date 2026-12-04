use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::module::Module;
use inkwell::types::{IntType, PointerType, StructType};
use inkwell::values::{FunctionValue, IntValue, PointerValue};
use inkwell::IntPredicate;

use super::add_strict::build_add_loop;
use super::heap_array::{
    build_element_count, build_load_buf, build_load_dim, build_new_heap_array,
};

pub fn build_array_add<'ctx>(
    context: &'ctx Context,
    module: &Module<'ctx>,
    builder: &Builder<'ctx>,
    descriptor_type: StructType<'ctx>,
    ptr_type: PointerType<'ctx>,
    size_type: IntType<'ctx>,
    elem_type: inkwell::types::IntType<'ctx>,
    rank: u32,
) -> FunctionValue<'ctx> {
    let fn_type = ptr_type.fn_type(&[ptr_type.into(), ptr_type.into()], false);
    let function = module.add_function("array_add", fn_type, None);

    let entry = context.append_basic_block(function, "entry");
    let check_a_scalar = context.append_basic_block(function, "check_a_scalar");
    let check_b_scalar = context.append_basic_block(function, "check_b_scalar");
    let mismatch_bb = context.append_basic_block(function, "shape_mismatch");
    let elementwise_bb = context.append_basic_block(function, "elementwise");
    let scalar_a_bb = context.append_basic_block(function, "scalar_a"); // a broadcasts over b
    let scalar_b_bb = context.append_basic_block(function, "scalar_b"); // b broadcasts over a
    let done_bb = context.append_basic_block(function, "done");

    builder.position_at_end(entry);
    let a_ptr = function.get_nth_param(0).unwrap().into_pointer_value();
    let b_ptr = function.get_nth_param(1).unwrap().into_pointer_value();

    let a_dims = builder
        .build_struct_gep(descriptor_type, a_ptr, 3, "a_dims")
        .unwrap();
    let b_dims = builder
        .build_struct_gep(descriptor_type, b_ptr, 3, "b_dims")
        .unwrap();

    let a_count = build_element_count(builder, size_type, rank, a_dims, "a_count");
    let b_count = build_element_count(builder, size_type, rank, b_dims, "b_count");

    let mut shapes_equal = context.bool_type().const_int(1, false);
    for i in 0..rank {
        let av = build_load_dim(builder, size_type, rank, a_dims, i, "a_shape");
        let bv = build_load_dim(builder, size_type, rank, b_dims, i, "b_shape");
        let eq = builder
            .build_int_compare(IntPredicate::EQ, av, bv, "dim_eq")
            .unwrap();
        shapes_equal = builder.build_and(shapes_equal, eq, "shapes_equal").unwrap();
    }

    let one = size_type.const_int(1, false);
    let a_is_scalar = builder
        .build_int_compare(IntPredicate::EQ, a_count, one, "a_is_scalar")
        .unwrap();
    let b_is_scalar = builder
        .build_int_compare(IntPredicate::EQ, b_count, one, "b_is_scalar")
        .unwrap();

    builder
        .build_conditional_branch(shapes_equal, elementwise_bb, check_a_scalar)
        .unwrap();

    builder.position_at_end(check_a_scalar);
    builder
        .build_conditional_branch(a_is_scalar, scalar_a_bb, check_b_scalar)
        .unwrap();

    builder.position_at_end(check_b_scalar);
    builder
        .build_conditional_branch(b_is_scalar, scalar_b_bb, mismatch_bb)
        .unwrap();

    // --- trap ---
    builder.position_at_end(mismatch_bb);
    let abort_fn = module.get_function("abort").unwrap_or_else(|| {
        module.add_function("abort", context.void_type().fn_type(&[], false), None)
    });
    builder.build_call(abort_fn, &[], "abort_call").unwrap();
    builder.build_unreachable().unwrap();

    // --- elementwise: shapes match, use a's dims for result ---
    builder.position_at_end(elementwise_bb);
    let result_ew = build_alloc_result(
        context,
        builder,
        descriptor_type,
        size_type,
        elem_type,
        rank,
        a_count,
        a_dims,
    );
    let a_buf_ew = build_load_buf(builder, descriptor_type, ptr_type, a_ptr, "a");
    let b_buf_ew = build_load_buf(builder, descriptor_type, ptr_type, b_ptr, "b");
    let result_buf_ew = build_load_buf(builder, descriptor_type, ptr_type, result_ew, "result");
    build_add_loop(
        context,
        builder,
        function,
        elem_type,
        size_type,
        a_count,
        a_buf_ew,
        false,
        b_buf_ew,
        false,
        result_buf_ew,
        done_bb,
        "ew",
    );
    let elementwise_end_bb = builder.get_insert_block().unwrap(); // for phi

    // --- scalar_a: a is scalar, broadcasts over b's shape ---
    builder.position_at_end(scalar_a_bb);
    let result_sa = build_alloc_result(
        context,
        builder,
        descriptor_type,
        size_type,
        elem_type,
        rank,
        b_count,
        b_dims,
    );
    let a_buf_sa = load_buf(builder, descriptor_type, ptr_type, a_ptr, "a");
    let b_buf_sa = load_buf(builder, descriptor_type, ptr_type, b_ptr, "b");
    let result_buf_sa = load_buf(builder, descriptor_type, ptr_type, result_sa, "result");
    build_add_loop(
        context,
        builder,
        function,
        elem_type,
        size_type,
        b_count,
        a_buf_sa,
        true,
        b_buf_sa,
        false,
        result_buf_sa,
        done_bb,
        "sa",
    );
    let scalar_a_end_bb = builder.get_insert_block().unwrap();

    // --- scalar_b: b is scalar, broadcasts over a's shape ---
    builder.position_at_end(scalar_b_bb);
    let result_sb = build_alloc_result(
        context,
        builder,
        descriptor_type,
        size_type,
        elem_type,
        rank,
        a_count,
        a_dims,
    );
    let a_buf_sb = load_buf(builder, descriptor_type, ptr_type, a_ptr, "a");
    let b_buf_sb = load_buf(builder, descriptor_type, ptr_type, b_ptr, "b");
    let result_buf_sb = load_buf(builder, descriptor_type, ptr_type, result_sb, "result");
    build_add_loop(
        context,
        builder,
        function,
        elem_type,
        size_type,
        a_count,
        a_buf_sb,
        false,
        b_buf_sb,
        true,
        result_buf_sb,
        done_bb,
        "sb",
    );
    let scalar_b_end_bb = builder.get_insert_block().unwrap();

    // --- done: pick whichever result pointer was produced ---
    builder.position_at_end(done_bb);
    let result_phi = builder.build_phi(ptr_type, "result_ptr").unwrap();
    result_phi.add_incoming(&[
        (&result_ew, elementwise_end_bb),
        (&result_sa, scalar_a_end_bb),
        (&result_sb, scalar_b_end_bb),
    ]);
    builder
        .build_return(Some(&result_phi.as_basic_value()))
        .unwrap();

    function
}
