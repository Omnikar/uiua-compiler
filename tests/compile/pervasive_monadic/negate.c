#include "../decls.h"
#include "../../../runtime/uiua_runtime.h"

DECL_ARR(int64_t, 1);
DECL_ARR(int64_t, 2);
DECL_ARR(arr1_int64_t, 1);
DECL_ARR(uint32_t, 1);
BEGIN
OUTPUT(int64_t, val)
    assert(val == -1);
OUTPUT(int64_t, val)
    assert(val == -4);
OUTPUT(double, val)
    assert(val == -2.5);
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 3);
    assert(arr.ptr->data[0] == -1);
    assert(arr.ptr->data[1] == 2);
    assert(arr.ptr->data[2] == -3);
OUTPUT(arr2_int64_t, arr)
    assert(arr.dims[0] == 2);
    assert(arr.dims[1] == 2);
    assert(arr.ptr->data[0] == -1);
    assert(arr.ptr->data[1] == -2);
    assert(arr.ptr->data[2] == 3);
    assert(arr.ptr->data[3] == -4);
OUTPUT(arr1_arr1_int64_t, arr)
    assert(arr.dims[0] == 2);
    assert(arr.ptr->data[0].dims[0] == 3);
    assert(arr.ptr->data[0].ptr->data[0] == -1);
    assert(arr.ptr->data[0].ptr->data[1] == -2);
    assert(arr.ptr->data[0].ptr->data[2] == 3);
    assert(arr.ptr->data[1].dims[0] == 2);
    assert(arr.ptr->data[1].ptr->data[0] == -4);
    assert(arr.ptr->data[1].ptr->data[1] == 0);
OUTPUT(arr1_uint32_t, arr)
    assert(arr.dims[0] == 10);
    uint32_t correct[10] = U"Ab.*!Yz¬∫😈";
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 6);
    int64_t correct[6] = {INT_NEG_INFINITY, INT_INFINITY, INT_NAN, -10, 21, 0};
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
END
