## Store
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `rg -n -e 'features store' -e 'fw-emu:' -e 'fw-debug:' Makefile` | `Makefile` | Показує, які цілі збирають прошивку з Caviar | Канон: `store.release_feature` |
| `rg -n -e http_get -e http_poll -e http_stop os/ vendor/ tools/ -g '*.rs'` | `os/hal/src/lib.rs`, `os/platform/sc6531/src/net.rs` | Знаходить реалізації та виклики HTTP-межі платформи | Перед зміною `Platform::http_*` |
| `cargo test -p sc-store` | `os/store/tests/install.rs` | Перевіряє розбір списку, встановлення й підпис | Після змін у `os/store` |
| `cargo test -p sc-https` | `os/https` | Перевіряє HTTPS-клієнт | Після змін у `os/https` |
| `(cd tools/sim && cargo test --test store)` | `tools/sim/tests/store.rs` | Перевіряє магазин у симуляторі | Симулятор використовує HTTP без TLS |

## RAM Boot
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `cargo test -p sc-ramboot --target aarch64-apple-darwin` | `os/ramboot/src/lib.rs` | Перевіряє приймач образу: кадри, межі, тайм-аути, підпис | Таргет для Mac на Apple Silicon; на іншому комп'ютері вкажіть свій |
| `(cd tools/debug && python3 -m unittest test_ram)` | `tools/debug/test_ram.py`, `tools/debug/ram.py` | Перевіряє сторону комп'ютера | Телефон не потрібен |
| `rg -n -e BASE -e CAPACITY -e WINDOW -e IDLE -e TOTAL os/ramboot/src/lib.rs tools/debug/ram.py` | `os/ramboot/src/lib.rs`, `tools/debug/ram.py` | Показує адреси, розміри й тайм-аути з обох боків | Значення мають збігатися; канон: `ramboot.trial_region` |
| `rg -n -e '@00090c14' -e '@00090bd4' vendor/ergo/e281/re/ps.S` | `vendor/ergo/e281/re/ps.S` | Показує місце переходу на нашу ОС у прошивці вендора | `soc:sc6531e`; канон: `boot.nor_hook` |
| `make check-release` | `tools/check_release.sh` | Перевіряє, що у звичайній прошивці немає коду RAM boot | Перед випуском; спершу виконує `make fw`, тож збільшує номер збірки |

## Caviar
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `cargo test -p sc-abi -p sc-kernel -p sc-appmgr -p mkapp -p sc-lzma -p sc-store` | `os/abi/src/header.rs`, `os/kernel/src/loader.rs`, `os/appmgr/tests/index.rs`, `os/lzma/tests/round.rs`, `tools/mkapp/tests/metadata.rs` | Перевіряє формат, завантажувач, список застосунків, пакувальник і підпис | Якщо `cargo` не знайдено: `export PATH="$HOME/.cargo/bin:$PATH"` |
| `cargo test -p dev-sim --test e2e` | `tools/sim/tests/e2e.rs` | Перевіряє весь шлях застосунку в симуляторі | Після змін у форматі або завантажувачі |
| `rg -n -e intent_open -e resource_read -e resource_size os apps` | `os/abi/src/sysapi.rs` | Показує, чи з'явилися інтенти й читання ресурсів | Порожній результат означає, що це досі план |
| `rg -n -e _arena -e _stack_size vendor/ergo/e281 -g '*.x'` | `vendor/ergo/e281/memory.x`, `vendor/ergo/e281/trial.x`, `vendor/ergo/e281/layout.x` | Показує розміри пам'яті застосунків і стека | `soc:sc6531e`; звичайний і пробний образи відрізняються |

## Languages
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `make lang` | `tools/mkapp/src/lang.rs` | Збирає `build/lang/*.lng` з `lang/*.txt` | Відхиляє зайві чи пропущені `{}`, дублікати, літери поза шрифтом, пакет понад `LANG_MAX` |
| `make input` | `tools/mkapp/src/input.rs` | Збирає `build/input/*.inp` | Файл на 512 байтів = без T9: немає `lang/words/<code>.txt` |
| `cargo test -p sc-shell --test lang` | `os/shell/tests/lang.rs` | Перевіряє завантаження пакетів і повноту перекладів | Після зміни будь-якого тексту оболонки |
| `cargo test -p sc-kernel --test input` | `os/kernel/tests/input.rs` | Перевіряє розкладки, T9 і вибір без картки | Після змін у введенні або `lang/input/` |
| `cargo run -p sc-shell --example preview -- <outdir> build/lang/<code>.lng` | `os/shell/examples/preview.rs` | Малює екрани оболонки у PPM | `<outdir>` має існувати; шукати обрізані тексти |
| `rg -n -e LANG_MAX -e LANG_VERSION -e INPUT_VERSION -e INPUT_HEADER os/abi/src` | `os/abi/src/lang.rs`, `os/abi/src/input.rs` | Показує чинні межі й версії форматів | Звіряти з документацією |
