#include "uiua_runtime.h"

size_t elem_count(const size_t dims[], const size_t rank) {
  size_t count = 1;
  for (size_t i = 0; i < rank; ++i) {
    count *= dims[i];
  }
  return count;
}

void print_arr_bool(
  const bool data[],
  const size_t dims[],
  const size_t rank
) {
  if (rank == 0) { // scalar; print it and move on
    printf("%d\n", *data);
    return;
  }

  size_t last = dims[rank - 1];
  if (last == 0) { // n % 0 is ub
    return;
  }

  int *col_widths = calloc(last, sizeof(int));
  if (!col_widths) { // calloc could fail and return null
    return;
  }

  size_t len = 1;
  for (size_t r = 0; r < rank; r++) {
    len *= dims[r];
  }

  for (size_t i = 0; i < len; i++) {     // measure the max width per column for alignment
    char buf[32]; // i64::MIN is really long
    int n = snprintf(buf, sizeof(buf), "%d", data[i]);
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
  printf(" 𝔹\n");

  for (size_t i = 0; i < len; i++) {
    size_t col = i % last;
    if (col == 0) {
      printf("  ");
    }
    printf(
      "%*d%c",
      col_widths[col],
      data[i],                    // handle the last axis, which can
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

void print_arr_i64(
  const int64_t data[],
  const size_t dims[],
  const size_t rank
) {
  if (rank == 0) { // scalar; print it and move on
    printf("%lld\n", *data);
    return;
  }

  size_t last = dims[rank - 1];
  if (last == 0) { // n % 0 is ub
    return;
  }

  int *col_widths = calloc(last, sizeof(int));
  if (!col_widths) { // calloc could fail and return null
    return;
  }

  size_t len = 1;
  for (size_t r = 0; r < rank; r++) {
    len *= dims[r];
  }

  for (size_t i = 0; i < len; i++) {     // measure the max width per column for alignment
    char buf[32]; // i64::MIN is really long
    int n = snprintf(buf, sizeof(buf), "%lld", data[i]);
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
  printf(" ℤ\n");

  for (size_t i = 0; i < len; i++) {
    size_t col = i % last;
    if (col == 0) {
      printf("  ");
    }
    printf(
      "%*lld%c",
      col_widths[col],
      data[i],                    // handle the last axis, which can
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

void print_arr_f64(
  const double data[],
  const size_t dims[],
  const size_t rank
) {
  if (rank == 0) { // scalar; print it and move on
    printf("%f\n", *data);
    return;
  }

  size_t last = dims[rank - 1];
  if (last == 0) { // n % 0 is ub
    return;
  }

  int *col_widths = calloc(last, sizeof(int));
  if (!col_widths) { // calloc could fail and return null
    return;
  }

  size_t len = 1;
  for (size_t r = 0; r < rank; r++) {
    len *= dims[r];
  }

  for (size_t i = 0; i < len; i++) {     // measure the max width per column for alignment
    char buf[32]; // i64::MIN is really long
    int n = snprintf(buf, sizeof(buf), "%f", data[i]);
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
  printf(" ℝ\n");

  for (size_t i = 0; i < len; i++) {
    size_t col = i % last;
    if (col == 0) {
      printf("  ");
    }
    printf(
      "%*f%c",
      col_widths[col],
      data[i],                    // handle the last axis, which can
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

