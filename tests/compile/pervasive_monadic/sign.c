#include "../decls.h"
#include "../../../runtime/uiua_runtime.h"

DECL_ARR(bool, 1);
DECL_ARR(int64_t, 1);
BEGIN
OUTPUT(arr1_bool, arr)
    assert(arr.dims[0] == 2);
    assert(arr.ptr->data[0] == 0);
    assert(arr.ptr->data[1] == 1);
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 3);
    assert(arr.ptr->data[0] == -1);
    assert(arr.ptr->data[1] == 1);
    assert(arr.ptr->data[2] == 0);
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 3);
    assert(arr.ptr->data[0] == 1);
    assert(arr.ptr->data[1] == 0);
    assert(arr.ptr->data[2] == -1);
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 10);
    int64_t correct[] = {-1, 1, 0, 0, 0, -1, 1, 0, 0, 0};
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 6);
    int64_t correct[6] = {1, -1, INT_NAN, 1, -1, 0};
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
END
