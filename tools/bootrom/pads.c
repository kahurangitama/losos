// Capture once, before reopening USB. No host-selected addresses or pad writes.
#include "channel.h"
extern dl_channel_t dl_usb_channel;
void entry_main(void) {
    dl_channel_t *ch = &dl_usb_channel;
    uint32_t snapshot[] = {
        0x31444150, MEM4(0x8b00035c), MEM4(0x8b000360), MEM4(0x8b000364),
        MEM4(0x205000e0), MEM4(0x8b000228),
        MEM4(0x8c000004), MEM4(0x8c000008),
        MEM4(0x8c00013c), MEM4(0x8c000148),
        MEM4(0x8c00019c), MEM4(0x8c0001a0),
        MEM4(0x8c0001b4), MEM4(0x8c0001b8), MEM4(0x8c0001bc)
    };
    ch->open(ch, 0);
    for (;;) {
        if (ch->getchar(ch, 1) == 'P')
            ch->write(ch, snapshot, sizeof(snapshot));
    }
}
