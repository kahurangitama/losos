/* TJpgDec behind a flat interface, so the Rust side does not need its structs. */
#include "tjpgd.h"

typedef size_t (*music_jpeg_read)(void *ctx, unsigned char *buf, size_t n); /* buf == NULL: skip n bytes */
typedef int (*music_jpeg_size)(void *ctx, int w, int h);                    /* returns the downscale, 0..3 */
typedef void (*music_jpeg_rect)(void *ctx, const unsigned char *rgb, int left, int top, int w, int h);

struct job {
    void *ctx;
    music_jpeg_read read;
    music_jpeg_rect rect;
};

static size_t in_fn(JDEC *jd, uint8_t *buf, size_t n) {
    struct job *j = jd->device;
    return j->read(j->ctx, buf, n);
}

static int out_fn(JDEC *jd, void *bitmap, JRECT *r) {
    struct job *j = jd->device;
    j->rect(j->ctx, bitmap, r->left, r->top, r->right - r->left + 1, r->bottom - r->top + 1);
    return 1;
}

int music_jpeg(void *ctx, music_jpeg_read read, music_jpeg_size size, music_jpeg_rect rect) {
    static unsigned long pool[1536];
    JDEC jd;
    struct job j = {ctx, read, rect};
    JRESULT r = jd_prepare(&jd, in_fn, pool, sizeof pool, &j);
    if (r != JDR_OK) return r;
    return jd_decomp(&jd, out_fn, size(ctx, jd.width, jd.height));
}
