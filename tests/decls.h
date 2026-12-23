#include <assert.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

struct data_int {
  atomic_size_t rc;
  int64_t data[];
};

struct arr1_int {
  const struct data_int* ptr;
  size_t dims[1];
};

struct data_bool {
  atomic_size_t rc;
  bool data[];
};

struct arr1_bool {
  const struct data_bool* ptr;
  size_t dims[1];
};
