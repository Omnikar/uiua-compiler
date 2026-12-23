#include "../decls.h"
DECL_DATA(int64_t, int);
DECL_ARR(int, 1);
BEGIN
OUTPUT(arr1_int, shape)
    assert(shape.dims[0] == 0);
OUTPUT(arr1_int, shape)
    assert(shape.dims[0] == 1);
    assert(shape.ptr->data[0] == 3);
OUTPUT(arr1_int, shape)
    assert(shape.dims[0] == 2);
    assert(shape.ptr->data[0] == 2);
    assert(shape.ptr->data[1] == 3);
OUTPUT(arr1_int, shape)
    assert(shape.dims[0] == 2);
    assert(shape.ptr->data[0] == 3);
    assert(shape.ptr->data[1] == 2);
OUTPUT(arr1_int, shape)
    assert(shape.dims[0] == 1);
    assert(shape.ptr->data[0] == 2);
OUTPUT(arr1_int, shape)
    assert(shape.dims[0] == 1);
    assert(shape.ptr->data[0] == 0);
END
