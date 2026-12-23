#include "../decls.h"

void test_output(void* ptr) {
    static int STATE = 0;

    switch (STATE) {
        case 0: {
            assert(*(bool*)ptr == true);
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
            assert(*(bool*)ptr == false);
            break;
        }
        default: assert(0);
    }

    STATE++;
}
