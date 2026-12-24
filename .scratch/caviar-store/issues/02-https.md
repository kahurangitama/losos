# 02: HTTPS for the whole system

**What to build:** the system downloads from https:// addresses, first on the computer, then measured on the phone.

**Blocked by:** 01. The list of crates with sizes needs the owner's yes before any download.

**Status:** the library works on the computer and on the phone (recorded download); no network behind it yet, that is 03. Not committed.

- [x] TLS 1.3 only; 10-15 root certificates; no way to go on after a failed check
- [x] A wrong date is explained: "Check the date and time" (the reason is tested up to the store; not yet seen on a page)
- [x] Handshake time, code size and RAM measured on the phone
- [ ] Apps can download over HTTPS with the permission "Internet" (platform-coverage 16)

## Choice of crates (2026-12-24, before the first build; what came of it is below)

- `embedded-tls` 0.19.0 for the TLS 1.3 protocol (P-256, AES-GCM). Its own certificate check takes one CA that signs the site directly: not enough for real sites.
- `rustls-webpki` 0.103 for certificates: chain, name, dates. `rsa` 0.9, `p256`, `p384` 0.13 check the signatures; `webpki-roots` gives the root certificates.
- `rustls` is out: it needs `alloc::sync::Arc`, and thumbv5te has no atomics.
- GitHub Pages answers with RSA certificates only (Let's Encrypt, root ISRG Root X1); a handshake brings about 4.7 KB.
- Risks to settle by the first build: `rsa` needs a heap and pulls in `spin`, which may not build without atomics. Fallback: RSA verification over `crypto-bigint`, which is in the list anyway.
- Exact versions with checksums: `../https-crates.lock` (74 packages, 57 new, 3.4 MB).

## What was built (`os/https`, 2026-12-24)

- `embedded-tls` lives in `os/https/embedded-tls` with two changes: atomics from `portable-atomic`, and a server that lists groups unknown to the library no longer breaks the connection (OpenSSL 4 does that).
- The library does not notice a server that sends no certificate at all. `sc-https` does: without a proof the answer is `Untrusted`. Tested with such a server.
- RSA verification is our own (`rsa.rs`), compared with the `rsa` crate at 2048, 3072 and 4096 bits; `rsa` is for tests only.
- Real sites from the computer: `octocat.github.io` and `www.cloudflare.com` came whole; `ecc384.badssl.com` failed with `Network`, cause not looked into.

## Measured on the phone (0.7.0 from flash; an app in PSRAM; 8000-byte recorded download with a P-256 key exchange)

| Build | Handshake | Longest call | App code with TLS | Stack |
|---|---|---|---|---|
| size, Thumb | 937 ms | 332 ms | 301 KB | 10.5 KB |
| **size, ARM** | **310 ms** | **90 ms** | **276 KB** | **10.2 KB** |
| speed, ARM | 182 ms | 70 ms | 373 KB | 11.1 KB |

- KB of code = 1000 bytes. Memory for one download: 30 KB. The 8000 bytes themselves took 1 to 11 ms.
- Chosen: size, ARM. P-384 is about 145 KB of it.
- Unknown: the speed when the code runs from flash (`.cold`), where it has to go: RAM has no room for it. The recorded chain has the key sizes of GitHub Pages (RSA 2048, 2048, 4096), but one certificate fewer than its longest chain.
