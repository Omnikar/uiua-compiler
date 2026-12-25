#include "../../decls.h"
BEGIN
OUTPUT(bool, val) assert(val == 1);
OUTPUT(bool, val) assert(val == 0);
OUTPUT(int64_t, val) assert(val == -1);
OUTPUT(double, val) assert(val == 3.5);
END
