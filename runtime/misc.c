#include "misc.h"

size_t elem_count(const size_t dims[], const size_t rank) {
  size_t count = 1;
  for (size_t i = 0; i < rank; i++) {
    count *= dims[i];
  }
  return count;
}
