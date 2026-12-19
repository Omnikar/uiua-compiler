#include <stdlib.h>
#include <stdio.h>

size_t elem_count(const size_t dims[], const size_t rank);
void print_arr_i64(
  const int64_t data[],
  const size_t dims[],
  const size_t rank
);
void print_arr_f64(
  const double data[],
  const size_t dims[],
  const size_t rank
);
