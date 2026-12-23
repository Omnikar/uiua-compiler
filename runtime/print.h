#pragma once

#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>

void print_arr_bool(
  const bool data[],
  const size_t dims[],
  const size_t rank
);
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

