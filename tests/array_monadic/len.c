#include "../decls.h"

static int STATE = 0;
void test_output(const void* ptr) {
    switch (STATE) {
        case 0: {
            assert(*(bool*)ptr == 1);
            break;
        }
        case 1: {
            assert(*(int64_t*)ptr == 3);
            break;
        }
        case 2: {
            assert(*(int64_t*)ptr == 2);
            break;
        }
        case 3: {
            assert(*(int64_t*)ptr == 3);
            break;
        }
        case 4: {
            assert(*(int64_t*)ptr == 2);
            break;
        }
        case 5: {
            assert(*(bool*)ptr == 0);
            break;
        }
        default: assert(0);
    }
    STATE++;
}
void test_finish() {
    assert(STATE == 6);
}
