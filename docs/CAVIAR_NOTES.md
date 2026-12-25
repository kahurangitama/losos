# Caviar v1 Notes & Reference Checklist

- [ ] Verify `os/abi/src/header.rs` matches 32-byte LE layout and `flags` bit rules (`b2` always set for packed packages, `b7` sim-native excludes `b1-b2`).
- [ ] Confirm `os/store` enforces `verify_strict` Ed25519 over SHA-256(`"caviar app 1\0"` + pre-signature bytes) while card-copied apps may omit signature.
- [ ] Check `docs/LZMA_HW.md` packing invariants: `H <= 32`, 4-byte aligned holes, ascending non-overlapping ranges, CRC-32 over unpacked body (currently excludes relocations and resources).
- [ ] Verify `/saves/PERMS.DAT` key hashing and re-prompting behavior on *Deny* for `display.direct`, `camera`, and `bluetooth`.
- [ ] Audit `MENU.IDX` rebuild triggers, 160-byte entry layout, 36-tile window limit, and `BUNDLED` vs. card tie-breaking.
- [ ] Track open items: `intent_open` + `ERR_SELF`, resource `SysApi` additions, `sc-sdk` `launch_uri`, `caviar-pack` rename, and first hardware run of LZMA-packed `.cvr`.
