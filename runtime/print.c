#include <stdio.h>
#include <inttypes.h>
#include <stdlib.h>
#include "print.h"
#include "misc.h"

typedef int (*fmt_fn)(char* buf, size_t n, const void* elem);

static int fmt_bool(char* buf, size_t n, const void* e) {
  return snprintf(buf, n, "%d", *(const bool*)e);
}
static int fmt_i64(char* buf, size_t n, const void* e) {
  if (*(const int64_t*)e == INT_INFINITY) {
    return snprintf(buf, n, "%s", "inf");
  }
  if (*(const int64_t*)e == INT_NEG_INFINITY) {
    return snprintf(buf, n, "%s", "-inf");
  }
  if (*(const int64_t*)e == INT_NAN) {
    return snprintf(buf, n, "%s", "NaN");
  }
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

  for (size_t i = 0; i < len; i++) { // measure the max width per column for alignment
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
    printf(
      "%*s%c", col_widths[col],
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

void print_arr_bool(const bool data[], const size_t dims[], const size_t rank) {
  print_arr(data, sizeof(*data), fmt_bool, "𝔹", dims, rank);
}

void print_arr_int(const int64_t data[], const size_t dims[], const size_t rank) {
  print_arr(data, sizeof(*data), fmt_i64, "ℤ", dims, rank);
}

void print_arr_float(const double data[], const size_t dims[], const size_t rank) {
  print_arr(data, sizeof(*data), fmt_f64, "ℝ", dims, rank);
}

uint8_t utf32_to_utf8_bytes(uint32_t in, uint8_t* out) {
    if (in < 0x80) {
      out[0] = (uint8_t)in;
      return 1;
    } else if (in < 0x800) {
      out[0] = 0b11000000 | (uint8_t)(in >> 6);
      out[1] = 0b10000000 | (uint8_t)(in & 0x3F);
      return 2;
    } else if (in >= 0xd800 && in <= 0xdfff) {
      out[0] = 0xEF;
      out[1] = 0xBF;
      out[2] = 0xBD;
      return 3;
    } else if (in < 0x10000) {
      out[0] = 0b11100000 | (uint8_t)(in >> 12);
      out[1] = 0b10000000 | (uint8_t)((in >> 6) & 0x3F);
      out[2] = 0b10000000 | (uint8_t)(in & 0x3F);
      return 3;
    } else if (in < 0x110000) {
      out[0] = 0b11110000 | (uint8_t)(in >> 18);
      out[1] = 0b10000000 | (uint8_t)((in >> 12) & 0x3F);
      out[2] = 0b10000000 | (uint8_t)((in >> 6) & 0x3F);
      out[3] = 0b10000000 | (uint8_t)(in & 0x3F);
      return 4;
    } else {
      out[0] = 0xEF;
      out[1] = 0xBF;
      out[2] = 0xBD;
      return 3;
    }
}
static inline uint8_t utf32_to_utf8_size(uint32_t in) {
  return 1 + (in >= 0x80) + (in >= 0x800) + (in >= 0x10000) - (in >= 0x110000);
}
uint8_t* utf32_to_utf8_list(const uint32_t* in, size_t in_len, size_t* out_len) {
  uint8_t* out = malloc(in_len * sizeof(uint8_t));
  size_t idx = 0;
  while (idx < in_len && in[idx] < 0x80) {
    out[idx] = in[idx];
    idx++;
  }
  size_t utf8_idx = idx;
  if (idx < in_len){
    size_t len_rem = 0;
    for (size_t len_count_idx = idx; len_count_idx < in_len; len_count_idx++) {
      len_rem += utf32_to_utf8_size(in[len_count_idx]);
    }
    out = realloc(out, idx + len_rem * sizeof(uint8_t));
    while (idx < in_len){
      utf8_idx += utf32_to_utf8_bytes(in[idx], &out[utf8_idx]);
      idx++;
    }
  }
  *out_len = utf8_idx;
  return out;
}
void print_utf32(const uint32_t* in, size_t in_len) {
  size_t utf8_len;
  uint8_t* utf8 = utf32_to_utf8_list(in, in_len, &utf8_len);
  fwrite(utf8, 1, utf8_len, stdout);
  fflush(stdout);
  free(utf8);
}
void print_arr_char(const uint32_t data[], const size_t dims[], const size_t rank) {
  size_t len = 1;
  for (size_t r = 0; r < rank; r++) {
    len *= dims[r];
  }

  if (rank == 0) { // scalar; print it and move on
    printf("@");
    print_utf32(data, len);
    printf("\n");
    return;
  }

  if (rank == 1) {
    printf("\"");
    print_utf32(data, len);
    printf("\"");
    printf("\n");
    return;
  }

  size_t last = dims[rank - 1];
  if (last == 0) { // n % 0 is ub
    return;
  }

  size_t strides[rank];
  size_t prev = 1;
  for (int i = rank-1; i >= 0; i--) {
    strides[i] = prev*dims[i];
    prev = strides[i];
  }

  printf("╭─ ");
  for (size_t i = 0; i < rank; i++) {
    if (i > 0) {
      printf("×");
    }
    printf("%zu", dims[i]);
  }
  printf(" 𝕌\n");
  
  for (size_t i = 0; i < len; i += last){
    for (size_t j = 0; j < rank; j++){
      if (i % strides[j] == 0 && i != 0){
        printf("\n");
      }
    }
    printf("  \"");
    print_utf32(&data[i], last);
    printf("\"");
  }
  printf("\n");
  printf("╰─\n");
}
