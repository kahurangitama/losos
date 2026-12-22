/* Included before every codec source: their heap is an arena in the app (src/codec.rs), emptied before each use. */
#pragma once
#include <stdlib.h>
#include <string.h>
void *rec_alloc(size_t n);
void *rec_calloc(size_t n, size_t size);
void *rec_realloc(void *p, size_t n);
#define malloc rec_alloc
#define calloc rec_calloc
#define realloc rec_realloc
#define free(p) ((void)(p))
