#include "../decls.h"
DECL_DATA(int64_t, int);
DECL_ARR(int, 1);
DECL_ARR(int, 2);
DECL_DATA(arr1_int, arr1_int);
DECL_ARR(arr1_int, 1);
DECL_DATA(uint32_t, char32);
DECL_ARR(char32, 1);
BEGIN
OUTPUT(int64_t, val)
    assert(val == -1);
OUTPUT(int64_t, val)
    assert(val == -4);
OUTPUT(double, val)
    assert(val == -2.5);
OUTPUT(arr1_int, arr)
    assert(arr.dims[0] == 3);
    assert(arr.ptr->data[0] == -1);
    assert(arr.ptr->data[1] == 2);
    assert(arr.ptr->data[2] == -3);
OUTPUT(arr2_int, arr)
    assert(arr.dims[0] == 2);
    assert(arr.dims[1] == 2);
    assert(arr.ptr->data[0] == -1);
    assert(arr.ptr->data[1] == -2);
    assert(arr.ptr->data[2] == 3);
    assert(arr.ptr->data[3] == -4);
OUTPUT(arr1_arr1_int, arr)
    assert(arr.dims[0] == 2);
    assert(arr.ptr->data[0].dims[0] == 3);
    assert(arr.ptr->data[0].ptr->data[0] == -1);
    assert(arr.ptr->data[0].ptr->data[1] == -2);
    assert(arr.ptr->data[0].ptr->data[2] == 3);
    assert(arr.ptr->data[1].dims[0] == 2);
    assert(arr.ptr->data[1].ptr->data[0] == -4);
    assert(arr.ptr->data[1].ptr->data[1] == 0);
OUTPUT(arr1_char32, arr)
    assert(arr.dims[0] = 10);
    uint32_t correct[10] = {0x41, 0x62, 0x2E, 0x2A, 0x21, 0x59, 0x7A, 0xAC, 0x222B, 0x1F608};
    for (int i = 0; i < 10; i++) {
        assert(arr.ptr->data[i] == correct[i]);
    }
END
