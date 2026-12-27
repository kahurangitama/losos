---
source_path: losos-mail 0.1.0 (docs/INTEGRATION.md in its archive)
status: active
---

# Mail (needs OS 0.9.7)

## Contracts

- `apps/mail`, id `com.sc6531e.mail`, permission `internet`. One account; IMAP on port 993, SMTP on 465, TLS from the first byte. No STARTTLS, no OAuth.
- **Protocols** in `apps/mail/core` = losos-mail 0.1.0 without `cache` and `sync`. Added: `Imap::heads` (UID, flags, From, Subject, Date of 20 letters in one question), `Imap::text` (fields and a piece of the text in one), `flag`, `move_to`, mailbox lists, `charset` (Windows-1251, KOI8-U, ISO-8859-5, Latin), `In-Reply-To`.
- **A letter** is fetched in pieces of 8 KB until its text is complete: of two versions the plain one is taken and the HTML not fetched; at most 128 KB as it comes, 48 KB of text, 2000 lines. HTML becomes text. Files are named, not fetched.
- **Sending**: the draft is on the card before the server is called and goes only after `250`. If the connection breaks after the end of the letter the user is told that it may have gone out; nothing is sent twice by itself.
- **Secret**: `secret_seal`. Without it (RAM trial after a restart, reset settings) the password is asked for again.
- **Time**: the clock of the phone is local without a zone; the app takes Ukrainian time (`when.rs`).
- Stop (right key) works while the network is waited for; 100 s without a word from the server = no connection.

## Servers (greeting and certificate checked with the phone's TLS code from a computer, 2026-12-28)

| Works | Does not |
|---|---|
| Gmail, ukr.net, Yahoo, Fastmail, Zoho, both ways | Outlook, Hotmail: OAuth only |
| iCloud: receiving | iCloud: sending (port 587, STARTTLS); GMX: its root certificate is not among ours |

## Verified

- Host tests; `tools/sim/tests/mail.rs`: the app against a small server. `SIM_WEB=1` lets the simulator talk to real servers.
- `[PENDING]` A real account; the phone; the time and data a list of 20 takes over the mobile network.
