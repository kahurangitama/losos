## Audio
- `audio.dma_channels`: `linear_one_shot_no_ring` | `status: canonical` | `soc:sc6531e` | `ref: os/platform/sc6531/src/audio.rs` | note: ch4->DA0, ch3->DA1; апаратний ring/wrap дає wrap error
- `audio.adi_bus`: `16bit_via_adi_fifo_0x8200_1xxx` | `status: canonical` | `soc:sc6531e` | `ref: hw::adi_read/adi_write` | note: регістри 0x8200_1xxx не є звичайним 32-бітним MMIO
- `audio.dcache_clean`: `clean_dcache_before_dma` | `status: canonical` | `soc:all` | note: обов'язково очищати D-cache перед стартом DMA з PSRAM

## Store
- `store.release_feature`: `enabled_by_make_fw` | `status: canonical` | `soc:sc6531e` | `ref: Makefile` | note: fw-emu і fw-debug збираються без Caviar
- `store.package_signature`: `ed25519_over_sha256_prefixed` | `status: canonical` | `soc:all` | `ref: os/store/src/lib.rs` | note: префікс "caviar app 1\0"; список не підписаний
- `store.list_limits`: `46_apps_12KiB` | `status: canonical` | `soc:all` | `ref: os/store/src/list.rs`
- `https.memory`: `shares_camera_frame_buffer` | `status: canonical` | `soc:sc6531e` | `ref: os/platform/sc6531/src/net.rs` | note: завантаження і камера взаємовиключні

## RAM boot
- `boot.nor_hook`: `0x90c14 b 0x564 -> b 0x100000` | `status: canonical` | `soc:sc6531e` | `ref: tools/mkapp/src/flash.rs`
- `ramboot.trial_region`: `0x04300000..0x04400000` | `status: canonical` | `soc:sc6531e` | `ref: os/ramboot/src/lib.rs, vendor/ergo/e281/trial.x`
- `ramboot.signature`: `ed25519(sha256(header56 + image))` | `status: canonical` | `soc:sc6531e` | `ref: os/ramboot/src/lib.rs`

## Caviar
- `cvr.format`: `CAVR_v1_header32_no_offsets` | `status: canonical` | `soc:all` | `ref: os/abi/src/header.rs`
- `cvr.executable`: `pie_at_0_relative_relocs_lzma_crc32` | `status: canonical` | `soc:all` | `ref: os/kernel/src/loader.rs`
- `cvr.permissions`: `0_display.direct_1_camera_2_bluetooth_3_microphone` | `status: canonical` | `soc:all` | `ref: os/abi/src/header.rs`
- `cvr.duplicate_id`: `newest_then_firmware_then_smallest_name` | `status: canonical` | `soc:all` | `ref: os/appmgr/src/lib.rs`
- `cvr.lzma_block`: `0x20e00000_align32_first_byte_0x5a` | `status: canonical` | `soc:sc6531e` | `ref: os/platform/sc6531/src/lzma.rs`
