/* What the decoders need from a libc. The heap is a bump arena owned by the Rust side, reset between tracks. */
#include <stddef.h>
extern void *music_alloc(size_t n);
void *helix_malloc(int n) { return music_alloc((size_t)n); }
void helix_free(void *p) { (void)p; }
#ifdef ESP_PLATFORM
#if defined(__arm__) && !defined(__APPLE__)
void *malloc(size_t n) { return music_alloc(n); }
void free(void *p) { (void)p; }
int printf(const char *f, ...) { (void)f; return 0; }
#endif
#endif
