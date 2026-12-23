#include "../decls.h"

static int STATE = 0;
void test_output(const void* ptr) {
    struct arr1_int shape = *(const struct arr1_int*)ptr;
    size_t rank = shape.dims[0];
    switch (STATE) {
        case 0: {
            assert(rank == 0);
            break;
        }
        case 1: {
            assert(rank == 1);
            assert(shape.ptr->data[0] == 3);
            break;
        }
        case 2: {
            assert(rank == 2);
            assert(shape.ptr->data[0] == 2);
            assert(shape.ptr->data[1] == 3);
            break;
        }
        case 3: {
            assert(rank == 2);
            assert(shape.ptr->data[0] == 3);
            assert(shape.ptr->data[1] == 2);
            break;
        }
        case 4: {
            assert(rank == 1);
            assert(shape.ptr->data[0] == 2);
            break;
        }
        case 5: {
            assert(rank == 1);
            assert(shape.ptr->data[0] == 0);
            break;
        }
        default: assert(0);
    }
    STATE++;
}
void test_finish() {
    assert(STATE == 6);
}
