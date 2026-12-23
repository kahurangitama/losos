# Glossary

Words this project uses with one meaning.

**Bluetooth session** (сеанс Bluetooth): the one owner of Bluetooth power, pairing, sending and receiving, from switching on to switching off. Lives in the kernel (`os/kernel/src/bluetooth.rs`). The shell and apps ask it for things; only the diagnostics page talks to the controller past it. _Avoid_: connection, link.

**Bond**: the address, link key and name of the device paired last, kept in `/BTBOND.BIN` so that it reconnects without a code. The link key is a secret.

**Offer**: a file the paired device wants to send, before the user has answered. _Avoid_: request.

**Incoming file**: an offer and what became of it: asked, moving, received or not received. It lasts until the user has seen the end, in one window over the shell or the running app, which stands still meanwhile.
