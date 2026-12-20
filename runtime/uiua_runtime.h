#pragma once

#include <stdlib.h>
#include <stdio.h>
#include <stdbool.h>

struct uiua_exception {
    enum {
        SHAPE_MISMATCH,
    } kind;
    size_t line;
    size_t col;
    char *source_file;
    union {
        struct {
            size_t axis_i;
            size_t lhs_len;
            size_t rhs_len;
        } shape_mismatch;
    } data;
};

size_t elem_count(const size_t dims[], const size_t rank);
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
