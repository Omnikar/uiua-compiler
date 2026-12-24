#include "../decls.h"
DECL_DATA(bool, bool);
DECL_ARR(bool, 1);
DECL_DATA(int64_t, int);
DECL_ARR(int, 1);
BEGIN
OUTPUT(arr1_bool, arr)
    assert(arr.dims[0] == 2);
    assert(arr.ptr->data[0] == 0);
    assert(arr.ptr->data[1] == 1);
OUTPUT(arr1_int, arr)
    assert(arr.dims[0] == 3);
    assert(arr.ptr->data[0] == -1);
    assert(arr.ptr->data[1] == 1);
    assert(arr.ptr->data[2] == 0);
OUTPUT(arr1_int, arr)
    assert(arr.dims[0] == 3);
    assert(arr.ptr->data[0] == 1);
    assert(arr.ptr->data[1] == 0);
    assert(arr.ptr->data[2] == -1);
OUTPUT(arr1_int, arr)
    assert(arr.dims[0] = 10);
    int64_t correct[10] = {-1, 1, 0, 0, 0, -1, 1, 0, 0, 0};
    for (int i = 0; i < 10; i++) {
        assert(arr.ptr->data[i] == correct[i]);
    }
END
