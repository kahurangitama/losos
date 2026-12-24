# Glossary

Words this project uses with one meaning.

**Bluetooth session** (сеанс Bluetooth): the one owner of Bluetooth power, pairing, sending and receiving, from switching on to switching off. Lives in the kernel (`os/kernel/src/bluetooth.rs`). The shell and apps ask it for things; nothing talks to the controller past it. _Avoid_: connection, link.

**Bond**: the address, link key and name of the device paired last, kept in `/BTBOND.BIN` so that it reconnects without a code. The link key is a secret.

**Offer**: a file the paired device wants to send, before the user has answered. _Avoid_: request.

**Incoming file**: an offer and what became of it: asked, moving, received or not received. It lasts until the user has seen the end, in one window over the shell or the running app, which stands still meanwhile.

**Caviar**: the app store, a built-in page of the shell. Also the name of the package format (`.cvr`).

**Built-in app** (вбудований застосунок): an app whose package is in the firmware, so it works without a card: Files. Browser, Clock and the others are apps on the card. _Avoid_ for the shell's own entries (Messages, Contacts, Phone, Settings, Caviar).

**Repository** (репозиторій): the folder on a server that Caviar installs from: the list, the icons, the signed packages. _Avoid_: catalogue, market.

**Update**: an app in the repository's list with a higher version than the one installed under the same id.
