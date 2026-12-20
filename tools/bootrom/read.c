// SC6531E ARM9, entered by the stock USB downloader in IRAM.
// No NOR driver. Return only boot context and fixed pages of the low IROM alias.
#include "channel.h"
extern dl_channel_t dl_usb_channel;
void entry_main(void) {
    dl_channel_t *ch = &dl_usb_channel;
    uint32_t ctx[] = {0x314d4f52, MEM4(0x8b00035c), MEM4(0x8b000360),
        MEM4(0x8b000364), MEM4(0x8b000228), MEM4(0x8c00013c), MEM4(0x8c000148)};
    ch->open(ch, 0);
    for (;;) {
        if (ch->getchar(ch, 1) != 'R') continue;
        unsigned page = ch->getchar(ch, 1);
        page |= (unsigned)ch->getchar(ch, 1) << 8;
        if (ch->getchar(ch, 1) != '!') continue;
        if (page == 0xffff) {
            ch->write(ch, ctx, sizeof(ctx));
        } else if (page < 88 * 32 && ctx[2] == 0x53433635) {
            uint32_t data[9];
            data[0] = page;
            for (unsigned i = 0; i < 8; ++i)
                data[1+i] = MEM4(page * 32 + i * 4);
            ch->write(ch, data, sizeof(data));
        }
    }
}
