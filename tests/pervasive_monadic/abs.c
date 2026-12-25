#include <string.h>

#include "../decls.h"
DECL_DATA(uint32_t, char32);
DECL_ARR(char32, 1);
BEGIN
OUTPUT(arr1_char32, arr)
    assert(arr.dims[0] == 10);
    uint32_t correct[10] = U"AB.*!YZ¬∫😈";
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
END
