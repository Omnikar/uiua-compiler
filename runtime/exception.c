#include "exception.h"
#include "misc.h"

char* fmt_exception(struct uiua_exception* status) {
  if (!status) {
    return NULL;
  }
  char* msg;
  switch (status->kind) {
    case INDEX_OOB:
      msg = alloc_sprintf(
        "%s:%zu:%zu: Index %zu out of bounds for array of length %zu",
        status->source_file,
        status->line,
        status->col,
        status->data.index_oob.index,
        status->data.index_oob.len
      );
      break;
    default:
      msg = alloc_sprintf(
        "%s:%zu:%zu: Runtime error",
        status->source_file,
        status->line,
        status->col
      );
      break;
  }
  return msg;
}
