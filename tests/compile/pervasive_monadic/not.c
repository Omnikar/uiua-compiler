#include "../decls.h"
#include "../../../runtime/uiua_runtime.h"

DECL_ARR(int64_t, 1);
BEGIN
OUTPUT(bool, val) assert(val == 1);
OUTPUT(bool, val) assert(val == 0);
OUTPUT(int64_t, val) assert(val == -1);
OUTPUT(double, val) assert(val == 3.5);
OUTPUT(arr1_int64_t, arr)
    assert(arr.dims[0] == 6);
    int64_t correct[6] = {INT_NEG_INFINITY, INT_INFINITY, INT_NAN, -9, 22, 1};
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
END
