#include "shine.h"
#include "types.h"
#include "psy.h"
#include "resample.h"
#include "l3loop.h"

/* rec_alloc keeps the size in the 8 bytes before a block. */
void *rec_calloc(size_t n, size_t size) {
    void *p = rec_alloc(n * size);
    return p ? memset(p, 0, n * size) : p;
}
void *rec_realloc(void *p, size_t n) {
    void *q = rec_alloc(n);
    size_t old = p ? ((size_t *)((char *)p - 8))[0] : 0;
    if (q && p) memcpy(q, p, old < n ? old : n);
    return q;
}
void *helix_malloc(int n) { return rec_alloc((size_t)n); }
void helix_free(void *p) { (void)p; }
#ifdef __arm__
int printf(const char *f, ...) { (void)f; return 0; }
#endif

shine_t rec_mp3_open(int rate, int kbps) {
    shine_config_t c;
    c.wave.channels = 1;
    c.wave.samplerate = rate;
    shine_set_config_mpeg_defaults(&c.mpeg);
    c.mpeg.mode = SHINE_MONO;
    c.mpeg.bitrate = kbps;
    c.mpeg.quality = 0;
    return shine_initialise(&c);
}

/* Quality 0 uses neither the psychoacoustic model (its tables are 450 KB of source) nor the resampler nor SIMD. */
const shine_kernels_t *shine_kernels_avx2(void) { return NULL; }
const shine_kernels_t *shine_kernels_neon(void) { return NULL; }
int shine_psy_initialise(shine_global_config *c) { c->psy = NULL; return 0; }
int shine_psy_block_types(shine_global_config *c, int stride) { (void)c; return stride; }
int shine_psy_cutoff(int bitrate, int channels, int joint) { (void)bitrate, (void)channels, (void)joint; return 0; }
void shine_psy_lowpass(const psy_model_t *m, int32_t *l, int32_t (*s)[192]) { (void)m, (void)l, (void)s; }
void shine_psy_frame(shine_global_config *c) { (void)c; }
int shine_resample_rate(int samplerate, int bitrate, int cutoff) { (void)bitrate, (void)cutoff; return samplerate; }
shine_resampler_t *shine_resampler_open(int in, int out, int channels) { (void)in, (void)out, (void)channels; return NULL; }
void shine_resampler_close(shine_resampler_t *r) { (void)r; }
int shine_resample_bound(const shine_resampler_t *r, int count) { (void)r; return count; }
int shine_resample(shine_resampler_t *r, const int16_t *const *in, int stride, int count, int16_t *const *out) {
    (void)r, (void)in, (void)stride, (void)count, (void)out;
    return 0;
}
void shine_psy_granule_bits(shine_global_config *c, int gr) { (void)c, (void)gr; }
int shine_psy_channel_bits(const shine_global_config *c, int gr, int ch) { (void)c, (void)gr, (void)ch; return 0; }
int shine_psy_allocate(shine_global_config *c, int ix[GRANULE_SIZE], int gr, int ch, int max_bits) {
    (void)c, (void)ix, (void)gr, (void)ch, (void)max_bits;
    return 0;
}
