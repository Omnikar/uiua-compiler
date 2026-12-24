#include "../decls.h"
DECL_DATA(uint32_t, char32);
DECL_ARR(char32, 1);
BEGIN
OUTPUT(arr1_char32, arr)
    assert(arr.dims[0] = 10);
    uint32_t correct[10] = {0x41, 0x42, 0x2E, 0x2A, 0x21, 0x59, 0x5A, 0xAC, 0x222B, 0x1F608};
    for (int i = 0; i < 10; i++) {
        assert(arr.ptr->data[i] == correct[i]);
    }
END
