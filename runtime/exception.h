#pragma once

#include <stddef.h>

struct uiua_exception {
    enum {
        INDEX_OOB,
        SHAPE_MISMATCH,
    } kind;
    char* source_file;
    size_t line;
    size_t col;
    union {
        struct {
            size_t index;
            size_t len;
        } index_oob;
        struct {
            size_t axis_i;
            size_t lhs_len;
            size_t rhs_len;
        } shape_mismatch;
    } data;
};

char* fmt_exception(struct uiua_exception* status);
