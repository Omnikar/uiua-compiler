#include "../decls.h"
#include "../../../runtime/uiua_runtime.h"
DECL_ARR(uint32_t, 1);
DECL_ARR(int64_t, 1);
BEGIN
OUTPUT(arr1_uint32_t, arr)
    assert(arr.dims[0] == 10);
    uint32_t correct[10] = U"AB.*!YZ¬∫😈";
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 6);
    int64_t correct[6] = {INT_INFINITY, INT_INFINITY, INT_NAN, 10, 21, 0};
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 2);
    assert(arr.ptr->data[0] == INT_INFINITY);
    assert(arr.ptr->data[1] == INT_NAN);
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 2);
    assert(arr.ptr->data[0] == INT_INFINITY);
    assert(arr.ptr->data[1] == INT_INFINITY);
END
