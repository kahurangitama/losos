// Runs in the internal RAM of an SC6531E, sent there by the installer through the boot ROM. It reads the flash and the boot ROM; there is no
// code in it that writes or erases them. All it asks for from 16 on is in ../check (Rust): our own start, the panel, the keys.
//
// A request is four words: "LRD1", what, address, length. "read" (1): the same words back with the sum in place of the magic, then the data.
// "sum" (2): only the sum, read anew. From 48 on: the writer, if the page has sent it to the external RAM (../write). "who" (0): the three words of the chip id.
#include "channel.h"
extern dl_channel_t dl_usb_channel;

#define MAGIC 0x3144524cu
#define FLASH 0x10000000u
#define FLASH_MOST 0x01000000u
#define ROM_SIZE 0x16000u
#define MOST 4096u
// Gives the number of words it left in `to`, or -1.
int check(uint32_t what, uint32_t at, uint32_t n, uint32_t *to);
void launch(void);
uint32_t overlay(void); // where the writer is, once it was sent (../write); 0 before that

extern uint32_t __bss_start, __bss_end;
static uint32_t out[4 + MOST / 4];

static int allowed(uint32_t at, uint32_t n, uint32_t most) {
    if ((at | n) & 3 || !n || n > most) return 0;
    return (at < ROM_SIZE && n <= ROM_SIZE - at) || (at >= FLASH && at - FLASH < FLASH_MOST && n <= FLASH_MOST - (at - FLASH));
}

void entry_main(void) {
    // the boot ROM has used this memory; it does not run any more
    for (uint32_t *p = &__bss_start; p < &__bss_end; p++) *(volatile uint32_t *)p = 0;
    dl_channel_t *ch = &dl_usb_channel;
    ch->open(ch, 0);
    for (;;) {
        // byte by byte until the magic stands there: so it finds its way back after a broken request
        uint32_t w = 0, q[3];
        do w = w >> 8 | (uint32_t)ch->getchar(ch, 1) << 24; while (w != MAGIC);
        for (int i = 0; i < 3; i++) {
            q[i] = 0;
            for (int k = 0; k < 32; k += 8) q[i] |= (uint32_t)ch->getchar(ch, 1) << k;
        }
        uint32_t what = q[0], at = q[1], n = q[2], a = 1, b = 0, words = 0;
        if (what == 0) {
            out[4] = MEM4(0x8b00035c); out[5] = MEM4(0x8b000360); out[6] = MEM4(0x8b000364);
            words = 3;
        } else if ((what == 1 && allowed(at, n, MOST)) || (what == 2 && allowed(at, n, FLASH_MOST))) {
            const volatile uint32_t *from = (const volatile uint32_t *)at;
            for (uint32_t i = 0; i < n / 4; i++) {
                uint32_t v = from[i];
                if (what == 1) out[4 + i] = v;
                a += v; b += a;
            }
            if (what == 1) words = n / 4;
        } else {
            // the bytes of a part come behind the request, and have to be taken in whatever they are for
            if ((what == 33 || what == 50) && n && n <= MOST && !(n & 3)) {
                for (uint32_t i = 0; i < n / 4; i++) {
                    uint32_t v = 0;
                    for (int k = 0; k < 32; k += 8) v |= (uint32_t)ch->getchar(ch, 1) << k;
                    out[4 + i] = v;
                    a += v; b += a;
                }
            } else if (what == 33 || what == 50) n = 0;
            int (*more)(uint32_t, uint32_t, uint32_t, uint32_t *) = what >= 48 ? (int (*)(uint32_t, uint32_t, uint32_t, uint32_t *))overlay() : 0;
            int k = what < 16 ? -1 : what < 48 ? check(what, at, n, out + 4) : more ? more(what, at, n, out + 4) : -1;
            if (k < 0) what = 0xffffffff; // refused
            else words = k;
        }
        out[0] = a ^ (b << 16 | b >> 16); out[1] = what; out[2] = at; out[3] = n;
        ch->write(ch, out, 16 + words * 4);
        if (what == 34) launch();
    }
}
