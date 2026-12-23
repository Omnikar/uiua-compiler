#include "uiua_runtime.h"

size_t elem_count(const size_t dims[], const size_t rank) {
  size_t count = 1;
  for (size_t i = 0; i < rank; i++) {
    count *= dims[i];
  }
  return count;
}

typedef int (*fmt_fn)(char* buf, size_t n, const void* elem);

static int fmt_bool(char* buf, size_t n, const void* e) {
  return snprintf(buf, n, "%d", *(const bool*)e);
}
static int fmt_i64(char* buf, size_t n, const void* e) {
  return snprintf(buf, n, "%" PRId64, *(const int64_t*)e);
}
static int fmt_f64(char* buf, size_t n, const void* e) {
  return snprintf(buf, n, "%g", *(const double*)e);
}

// static and not represented in the h file because you should use the external
// contract and add more wrappers when you need other datatypes
static void print_arr(
  const void* data,
  size_t elem_size,
  fmt_fn fmt,
  const char* type_name,
  const size_t dims[],
  const size_t rank
) {
  const char* bytes = data;
  char buf[32];

  if (rank == 0) { // scalar; print it and move on
    fmt(buf, sizeof(buf), data);
    puts(buf);
    return;
  }

  size_t last = dims[rank - 1];
  if (last == 0) { // n % 0 is ub
    return;
  }

  int* col_widths = calloc(last, sizeof(int));
  if (!col_widths) { // calloc could fail and return null
    return;
  }

  size_t len = elem_count(dims, rank);

  for (size_t i = 0; i < len;
       i++) { // measure the max width per column for alignment
    int n = fmt(buf, sizeof(buf), bytes + i * elem_size);
    if (n > 0) {
      size_t col = i % last;
      if (n > col_widths[col]) {
        col_widths[col] = n;
      }
    }
  }

  printf("╭─ ");
  for (size_t i = 0; i < rank; i++) {
    if (i > 0) {
      printf("×");
    }
    printf("%zu", dims[i]);
  }
  printf(" %s\n", type_name);

  for (size_t i = 0; i < len; i++) {
    size_t col = i % last;
    if (col == 0) {
      printf("  ");
    }
    fmt(buf, sizeof(buf), bytes + i * elem_size);
    printf("%*s%c", col_widths[col],
           buf,                        // handle the last axis, which can
           (i + 1) % last ? ' ' : '\n' // need either spaces or '\n'
    );

    if ((i + 1) % last == 0 && i + 1 < len) {
      size_t d = rank - 1;
      size_t p = last;
      while (d > 1) { // repeatedly emit newlines to indicate rank separation
        d--;
        p *= dims[d];
        if ((i + 1) % p == 0) {
          putchar('\n');
        }
      }
    }
  }
  free(col_widths);

  printf("╰─\n");
}

void print_arr_bool(const bool data[],
                    const size_t dims[],
                    const size_t rank) {
  print_arr(data, sizeof(*data), fmt_bool, "𝔹", dims, rank);
}

void print_arr_i64(const int64_t data[],
                   const size_t dims[],
                   const size_t rank) {
  print_arr(data, sizeof(*data), fmt_i64, "ℤ", dims, rank);
}

void print_arr_f64(const double data[],
                   const size_t dims[],
                   const size_t rank) {
  print_arr(data, sizeof(*data), fmt_f64, "ℝ", dims, rank);
}
