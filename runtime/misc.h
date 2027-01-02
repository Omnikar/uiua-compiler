#include <stddef.h>

#define RC_IMMORTAL SIZE_MAX

#define INT_INFINITY INT64_MAX
#define INT_NEG_INFINITY (INT64_MIN + 1)
#define INT_NAN INT64_MIN

size_t elem_count(const size_t dims[], const size_t rank);
char* alloc_sprintf(const char* fmt, ...);
