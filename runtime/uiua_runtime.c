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

uint8_t utf32_to_utf8_bytes(uint32_t in, uint8_t* out) {
    if (in < 0x80) {
      out[0] = (uint8_t)in;
      return 1;
    }
    else if (in < 0x800) {
      out[0] = 0b11000000 | (uint8_t)(in >> 6);
      out[1] = 0b10000000 | (uint8_t)(in & 0x3F);
      return 2;
    }
    else if (in >= 0xd800 && in <= 0xdfff) {
      out[0] = 0xEF;
      out[1] = 0xBF;
      out[2] = 0xBD;
      return 3;
    }
    else if (in < 0x10000) {
      out[0] = 0b11100000 | (uint8_t)(in >> 12);
      out[1] = 0b10000000 | (uint8_t)((in >> 6) & 0x3F);
      out[2] = 0b10000000 | (uint8_t)(in & 0x3F);
      return 3;
    }
    else if (in < 0x110000) {
      out[0] = 0b11110000 | (uint8_t)(in >> 18);
      out[1] = 0b10000000 | (uint8_t)((in >> 12) & 0x3F);
      out[2] = 0b10000000 | (uint8_t)((in >> 6) & 0x3F);
      out[3] = 0b10000000 | (uint8_t)(in & 0x3F);
      return 4;
    }
    else {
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
  size_t pass1_idx = 0;
  while (pass1_idx < in_len && in[pass1_idx] < 0x80) {
    out[pass1_idx] = in[pass1_idx];
    pass1_idx++;
  }
  size_t pass3_idx = pass1_idx;
  if (pass1_idx < in_len){
    size_t len_rem = 0;
    for (size_t pass2_idx = pass1_idx; pass2_idx < in_len; pass2_idx++) {
      len_rem += utf32_to_utf8_size(in[pass2_idx]);
    }
    out = realloc(out, pass1_idx + len_rem * sizeof(uint8_t));
    while (pass1_idx < in_len){
      pass3_idx += utf32_to_utf8_bytes(in[pass1_idx], &out[pass3_idx]);
      pass1_idx++;
    }
  }
  *out_len = pass3_idx;
  return out;
}
void print_utf32(const uint32_t* in, size_t in_len) {
  size_t utf8_len;
  uint8_t* utf8 = utf32_to_utf8_list(in, in_len, &utf8_len);
  fwrite(utf8, 1, utf8_len, stdout);
  fflush(stdout);
  free(utf8);
}
void print_arr_char(
  const uint32_t data[],
  const size_t dims[],
  const size_t rank
) {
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
