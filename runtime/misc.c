#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include "misc.h"

size_t elem_count(const size_t dims[], const size_t rank) {
  size_t count = 1;
  for (size_t i = 0; i < rank; i++) {
    count *= dims[i];
  }
  return count;
}

char* alloc_sprintf(const char* fmt, ...) {
  va_list args1, args2;
  va_start(args1, fmt);
  va_copy(args2, args1);

  size_t len = vsnprintf(NULL, 0, fmt, args1);
  va_end(args1);

  if (len < 0) {
    va_end(args2);
    return NULL;
  }

  char* buf = malloc(len + 1);
  if (!buf) {
    va_end(args2);
    return NULL;
  }

  vsnprintf(buf, len + 1, fmt, args2);
  va_end(args2);

  return buf;
}
