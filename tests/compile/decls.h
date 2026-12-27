#include <assert.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>
#include "../../runtime/exception.h"
#include "../../runtime/misc.h"

#define BEGIN \
  static int test_output_idx = __COUNTER__ + 1; \
  void test_output(const void* ptr) { \
    switch (test_output_idx++) { \
      { \

#define OUTPUT(typ, ident) \
        break; \
      } \
      case __COUNTER__: { \
        typ ident = *(typ*)ptr;

#define END \
        break; \
      } \
      default: assert(0); \
    } \
  } \
  void test_finish() { \
    assert(test_output_idx == __COUNTER__); \
    exit(0); \
  }

#define DECL_ARR(type, rank) \
  typedef struct arr##rank##_##type { \
    const struct { \
      atomic_size_t rc; \
      type data[]; \
    }* ptr; \
    size_t dims[rank]; \
  } arr##rank##_##type;
