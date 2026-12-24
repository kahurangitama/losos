# 02: HTTPS for the whole system

**What to build:** the system downloads from https:// addresses, first on the computer, then measured on the phone.

**Blocked by:** 01. The list of crates with sizes needs the owner's yes before any download.

**Status:** waiting for the owner

- [ ] TLS 1.3 only; 10-15 root certificates; no way to go on after a failed check
- [ ] A wrong date is explained: "Check date and time"
- [ ] Handshake time, code size and RAM measured on the phone
- [ ] Apps can download over HTTPS with the permission "Internet" (platform-coverage 16)
