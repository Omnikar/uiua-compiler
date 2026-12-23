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

typedef struct {
  atomic_size_t rc;
  int64_t data[];
} data_int;

typedef struct {
  const data_int* ptr;
  size_t dims[1];
} arr1_int;

typedef struct {
  atomic_size_t rc;
  bool data[];
} data_bool;

typedef struct {
  const data_bool* ptr;
  size_t dims[1];
} arr1_bool;
