#include "../decls.h"

static int STATE = 0;
void test_output(const void* ptr) {
    switch (STATE) {
        case 0: {
            struct arr1_int arr = *(const struct arr1_int*)ptr;
            assert(arr.dims[0] == 3);
            assert(arr.ptr->data[0] == 0);
            assert(arr.ptr->data[1] == 1);
            assert(arr.ptr->data[2] == 2);
            break;
        }
        case 1: {
            struct arr1_int arr = *(const struct arr1_int*)ptr;
            assert(arr.dims[0] == 3);
            assert(arr.ptr->data[0] == -1);
            assert(arr.ptr->data[1] == -2);
            assert(arr.ptr->data[2] == -3);
            break;
        }
        case 2: {
            struct arr1_bool arr = *(const struct arr1_bool*)ptr;
            assert(arr.dims[0] == 1);
            assert(arr.ptr->data[0] == 0);
            break;
        }
        case 3: {
            struct arr1_bool arr = *(const struct arr1_bool*)ptr;
            assert(arr.dims[0] == 0);
            break;
        }
        default: assert(0);
    }
    STATE++;
}
void test_finish() {
    assert(STATE == 4);
}
