#include <string.h>
#include "../decls.h"
DECL_ARR(uint32_t, 1);
BEGIN
OUTPUT(arr1_uint32_t, arr)
    assert(arr.dims[0] == 10);
    uint32_t correct[10] = U"AB.*!YZ¬∫😈";
    assert(!memcmp(correct, arr.ptr->data, sizeof(correct)));
END
