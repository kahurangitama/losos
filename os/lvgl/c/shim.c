/* The narrow C surface Rust talks to. Everything is an lv_obj_t* or plain integers. */
#include "lvgl.h"

extern uint32_t sc_lvgl_millis(void);
extern void sc_lvgl_flush(int x0, int y0, int x1, int y1, uint16_t *px, int last);

static lv_display_t *disp;

static void flush_cb(lv_display_t *d, const lv_area_t *a, uint8_t *px) {
    sc_lvgl_flush(a->x1, a->y1, a->x2, a->y2, (uint16_t *)px, lv_display_flush_is_last(d));
    lv_display_flush_ready(d);
}

void ui_init(int w, int h, void *buf, uint32_t bytes) {
    lv_init();
    lv_tick_set_cb(sc_lvgl_millis);
    disp = lv_display_create(w, h);
    lv_display_set_flush_cb(disp, flush_cb);
    lv_display_set_buffers(disp, buf, NULL, bytes, LV_DISPLAY_RENDER_MODE_PARTIAL);
}
void ui_set_buffer(void *buf, uint32_t bytes) {
    lv_display_set_buffers(disp, buf, NULL, bytes, LV_DISPLAY_RENDER_MODE_PARTIAL);
}
/* Render straight into two full-screen framebuffers, alternating; buf1 is drawn first. */
void ui_set_direct(void *buf1, void *buf2, uint32_t bytes) {
    lv_display_set_buffers(disp, buf1, buf2, bytes, LV_DISPLAY_RENDER_MODE_DIRECT);
}
uint32_t ui_run(void) { return lv_timer_handler(); }
void ui_refresh_now(void) { lv_refr_now(disp); }
int ui_animating(void) { return lv_anim_count_running() != 0; }

lv_obj_t *ui_screen(void) { return lv_screen_active(); }
void ui_clean(lv_obj_t *o) { lv_obj_clean(o); }
void ui_invalidate(lv_obj_t *o) { lv_obj_invalidate(o); }

lv_obj_t *ui_box(lv_obj_t *parent, int x, int y, int w, int h) {
    lv_obj_t *o = lv_obj_create(parent);
    lv_obj_remove_flag(o, LV_OBJ_FLAG_SCROLLABLE | LV_OBJ_FLAG_CLICKABLE);
    lv_obj_set_scrollbar_mode(o, LV_SCROLLBAR_MODE_OFF);
    lv_obj_set_pos(o, x, y);
    lv_obj_set_size(o, w, h);
    return o;
}
void ui_fill(lv_obj_t *o, uint32_t rgb, int opa, int radius) {
    lv_obj_set_style_bg_color(o, lv_color_hex(rgb), 0);
    lv_obj_set_style_bg_opa(o, opa, 0);
    lv_obj_set_style_radius(o, radius, 0);
}
void ui_gradient(lv_obj_t *o, uint32_t rgb_to) {
    lv_obj_set_style_bg_grad_color(o, lv_color_hex(rgb_to), 0);
    lv_obj_set_style_bg_grad_dir(o, LV_GRAD_DIR_VER, 0);
}
void ui_border(lv_obj_t *o, uint32_t rgb, int width, int opa) {
    lv_obj_set_style_border_color(o, lv_color_hex(rgb), 0);
    lv_obj_set_style_border_width(o, width, 0);
    lv_obj_set_style_border_opa(o, opa, 0);
}
void ui_scrollable(lv_obj_t *o) {
    lv_obj_add_flag(o, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_remove_flag(o, LV_OBJ_FLAG_SCROLL_ELASTIC | LV_OBJ_FLAG_SCROLL_MOMENTUM);
    lv_obj_set_scroll_dir(o, LV_DIR_VER);
    lv_obj_set_scrollbar_mode(o, LV_SCROLLBAR_MODE_AUTO);
    lv_obj_set_style_width(o, 3, LV_PART_SCROLLBAR);
    lv_obj_set_style_radius(o, 2, LV_PART_SCROLLBAR);
    lv_obj_set_style_bg_color(o, lv_color_hex(0x7d8b99), LV_PART_SCROLLBAR);
    lv_obj_set_style_bg_opa(o, 180, LV_PART_SCROLLBAR);
    lv_obj_set_style_pad_right(o, 1, LV_PART_SCROLLBAR);
}
void ui_scroll_to(lv_obj_t *o, int y, int anim) {
    lv_obj_update_layout(o);
    lv_obj_scroll_to_y(o, y, anim ? LV_ANIM_ON : LV_ANIM_OFF);
}

static const lv_font_t *const fonts[] = {
    &lv_font_montserrat_12, &lv_font_montserrat_14, &lv_font_montserrat_16,
    &lv_font_montserrat_18, &lv_font_montserrat_28, &lv_font_montserrat_48,
};
/* "Large" text: list rows and titles (14 and 16 px) go up one size. */
static int large_text;
void ui_set_large_text(int on) { large_text = on; }

/* align: 0 left, 1 centre, 2 right, within a box of width w */
lv_obj_t *ui_label(lv_obj_t *parent, int x, int y, int w, int font, uint32_t rgb, int align, const char *text) {
    lv_obj_t *l = lv_label_create(parent);
    lv_obj_set_pos(l, x, y);
    lv_obj_set_width(l, w);
    lv_label_set_long_mode(l, LV_LABEL_LONG_MODE_CLIP);
    if (large_text && (font == 1 || font == 2)) font++;
    lv_obj_set_style_text_font(l, fonts[font], 0);
    lv_obj_set_style_text_color(l, lv_color_hex(rgb), 0);
    lv_obj_set_style_text_align(l, align == 1 ? LV_TEXT_ALIGN_CENTER : align == 2 ? LV_TEXT_ALIGN_RIGHT : LV_TEXT_ALIGN_LEFT, 0);
    lv_label_set_text(l, text);
    return l;
}
void ui_text(lv_obj_t *l, const char *text) { lv_label_set_text(l, text); }

/* An RGB565 image; pixels stay where they are (flash or RAM). The descriptors come from a ring: a screen uses at
   most a wallpaper and 36 icons, and the ones of the screen before it are deleted when a new one is built. */
#define IMAGE_RING 64
lv_obj_t *ui_image(lv_obj_t *parent, int w, int h, const uint8_t *px) {
    static lv_image_dsc_t ring[IMAGE_RING];
    static unsigned next;
    lv_image_dsc_t *d = &ring[next++ % IMAGE_RING];
    d->header.magic = LV_IMAGE_HEADER_MAGIC;
    d->header.cf = LV_COLOR_FORMAT_RGB565;
    d->header.w = w;
    d->header.h = h;
    d->header.stride = w * 2;
    d->data_size = (uint32_t)w * h * 2;
    d->data = px;
    lv_obj_t *i = lv_image_create(parent);
    lv_image_set_src(i, d);
    return i;
}

/* An icon: w*h RGB565 pixels followed by w*h alpha bytes (RGB565A8), blended over what is behind it. Same ring. */
lv_obj_t *ui_icon(lv_obj_t *parent, int w, int h, const uint8_t *px) {
    static lv_image_dsc_t ring[IMAGE_RING];
    static unsigned next;
    lv_image_dsc_t *d = &ring[next++ % IMAGE_RING];
    d->header.magic = LV_IMAGE_HEADER_MAGIC;
    d->header.cf = LV_COLOR_FORMAT_RGB565A8;
    d->header.w = w;
    d->header.h = h;
    d->header.stride = w * 2;
    d->data_size = (uint32_t)w * h * 3;
    d->data = px;
    lv_obj_t *i = lv_image_create(parent);
    lv_image_set_src(i, d);
    return i;
}

void ui_ellipsis(lv_obj_t *l, int h) {
    /* never less than one line, or nothing is left of a label whose font was enlarged */
    int line = lv_font_get_line_height(lv_obj_get_style_text_font(l, 0));
    if (h < line) h = line;
    lv_obj_set_height(l, h);
    lv_label_set_long_mode(l, LV_LABEL_LONG_MODE_DOTS);
}

/* A separate screen for the running app, so that nothing it does can touch the launcher's widgets. */
static lv_obj_t *app_screen, *os_screen;

lv_obj_t *ui_app_screen(void) {
    if (!app_screen) {
        os_screen = lv_screen_active();
        app_screen = lv_obj_create(NULL);
        lv_obj_remove_flag(app_screen, LV_OBJ_FLAG_SCROLLABLE);
        lv_screen_load(app_screen);
    }
    return app_screen;
}
int ui_app_active(void) { return app_screen != NULL; }
void ui_app_end(void) {
    if (!app_screen) return;
    lv_screen_load(os_screen);
    lv_obj_delete(app_screen);
    app_screen = NULL;
}

void ui_set_y(lv_obj_t *o, int y) { lv_obj_set_y(o, y); }
void ui_set_size(lv_obj_t *o, int w, int h) { lv_obj_set_size(o, w, h); }
void ui_set_pos(lv_obj_t *o, int x, int y) { lv_obj_set_pos(o, x, y); }

/* ---- animations. All are ease-out and replace one already running on the same object and property. */
static void set_translate_x(void *o, int32_t v) { lv_obj_set_style_translate_x(o, v, 0); }
static void set_translate_y(void *o, int32_t v) { lv_obj_set_style_translate_y(o, v, 0); }
static void set_bg_opa(void *o, int32_t v) { lv_obj_set_style_bg_opa(o, v, 0); }

static void run_anim(lv_obj_t *o, lv_anim_exec_xcb_t cb, int from, int to, int ms) {
    lv_anim_delete(o, cb);
    lv_anim_t a;
    lv_anim_init(&a);
    lv_anim_set_var(&a, o);
    lv_anim_set_exec_cb(&a, cb);
    lv_anim_set_values(&a, from, to);
    lv_anim_set_duration(&a, ms);
    lv_anim_set_path_cb(&a, lv_anim_path_ease_out);
    lv_anim_start(&a);
}

int ui_child_count(lv_obj_t *o) { return (int)lv_obj_get_child_count(o); }

/* Slide the first `n` children of `parent` in from `dx` pixels to the side. The softkey bar (below y = 292) and
   full-screen backgrounds stay where they are. */
void ui_slide_in(lv_obj_t *parent, int n, int dx, int ms) {
    for (int i = 0; i < n && i < (int)lv_obj_get_child_count(parent); i++) {
        lv_obj_t *c = lv_obj_get_child(parent, i);
        /* style values: coordinates are not laid out yet */
        if (lv_obj_get_style_y(c, 0) >= 292 || lv_obj_get_style_height(c, 0) >= 300) continue;
        run_anim(c, set_translate_x, dx, 0, ms);
    }
}
/* Same as ui_slide_in, but from above or below. */
void ui_slide_children_y(lv_obj_t *parent, int n, int dy, int ms) {
    for (int i = 0; i < n && i < (int)lv_obj_get_child_count(parent); i++) {
        lv_obj_t *c = lv_obj_get_child(parent, i);
        if (lv_obj_get_style_y(c, 0) >= 292 || lv_obj_get_style_height(c, 0) >= 300) continue;
        run_anim(c, set_translate_y, dy, 0, ms);
    }
}
void ui_slide_y(lv_obj_t *o, int dy, int ms) { run_anim(o, set_translate_y, dy, 0, ms); }
/* The object was just moved by (-dx, -dy) relative to where it is drawn: glide it over, continuing from where a
   running glide is now. */
void ui_slide_from(lv_obj_t *o, int dx, int dy, int ms) {
    int cx = lv_obj_get_style_translate_x(o, LV_PART_MAIN), cy = lv_obj_get_style_translate_y(o, LV_PART_MAIN);
    run_anim(o, set_translate_x, dx + cx, 0, ms);
    run_anim(o, set_translate_y, dy + cy, 0, ms);
}
void ui_fade_fill(lv_obj_t *o, int from, int to, int ms) { run_anim(o, set_bg_opa, from, to, ms); }
