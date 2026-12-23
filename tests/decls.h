#include <assert.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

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
  }

#define DECL_DATA(type, name) \
  typedef struct data_##name { \
    atomic_size_t rc; \
    type data[]; \
  } data_##name;

#define DECL_ARR(name, rank) \
  typedef struct arr##rank##_##name { \
    const data_##name* ptr; \
    size_t dims[rank]; \
  } arr##rank##_##name;

DECL_DATA(bool, bool);
DECL_DATA(int64_t, int);

DECL_ARR(bool, 1);
DECL_ARR(int, 1);
DECL_ARR(int, 2);

DECL_DATA(arr1_int, arr1_int);

DECL_ARR(arr1_int, 1);
