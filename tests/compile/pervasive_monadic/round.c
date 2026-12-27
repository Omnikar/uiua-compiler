#include "../decls.h"
#include "../../../runtime/uiua_runtime.h"

DECL_ARR(int64_t, 1);
BEGIN
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 3);
    int64_t correct[3] = {INT_NEG_INFINITY, 10, -1};
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 3);
    int64_t correct[3] = {INT_INFINITY, 4, -4};
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 6);
    int64_t correct[6] = {INT_INFINITY, INT_NEG_INFINITY, INT_NAN, 1, -22, 0};
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
END
