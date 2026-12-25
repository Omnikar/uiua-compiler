#include "../../decls.h"
DECL_ARR(int64_t, 1);
DECL_ARR(arr1_int64_t, 1);
BEGIN
OUTPUT(bool, val) assert(val == 1);
OUTPUT(int64_t, val) assert(val == 4);
OUTPUT(int64_t, val) assert(val == 3);
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 2);
    assert(arr.ptr->data[0] == 1);
    assert(arr.ptr->data[1] == 2);
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 3);
    assert(arr.ptr->data[0] == 1);
    assert(arr.ptr->data[1] == 2);
    assert(arr.ptr->data[2] == 3);
OUTPUT(arr1_arr1_int64_t, arr)
    assert(arr.dims[0] == 2);
    assert(arr.ptr->data[0].dims[0] == 2);
    assert(arr.ptr->data[0].ptr->data[0] == 2);
    assert(arr.ptr->data[0].ptr->data[1] == 4);
    assert(arr.ptr->data[1].dims[0] == 3);
    assert(arr.ptr->data[1].ptr->data[0] == 6);
    assert(arr.ptr->data[1].ptr->data[1] == 8);
    assert(arr.ptr->data[1].ptr->data[2] == 10);
END
