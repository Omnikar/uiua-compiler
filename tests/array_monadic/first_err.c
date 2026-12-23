#include "../decls.h"
#include "../../runtime/uiua_runtime.h"
BEGIN
OUTPUT(struct uiua_exception, err)
    assert(err.kind == INDEX_OOB);
    assert(err.line == 1);
    assert(err.col == 5);
    assert(err.data.index_oob.index == 0);
    assert(err.data.index_oob.len == 0);
END
