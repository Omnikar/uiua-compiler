#include "../decls.h"
DECL_DATA(int64_t, int);
DECL_ARR(int, 1);
BEGIN
OUTPUT(arr1_int, arr)
    assert(arr.dims[0] = 10);
    int64_t correct[10] = {-1, 1, 0, 0, 0, -1, 1, 0, 0, 0};
    for (int i = 0; i < 10; i++) {
        assert(arr.ptr->data[i] == correct[i]);
    }
END
