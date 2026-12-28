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
| `make check-release` | `tools/check_release.sh` | Перевіряє, що у звичайній прошивці немає нічого службового: консолі, RAM boot, тестів, бенчмарків | Перед випуском; спершу виконує `make fw`, тож збільшує номер збірки |

## Caviar
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `cargo test -p sc-abi -p sc-kernel -p sc-appmgr -p mkapp -p sc-lzma -p sc-store` | `os/abi/src/header.rs`, `os/kernel/src/loader.rs`, `os/appmgr/tests/index.rs`, `os/lzma/tests/round.rs`, `tools/mkapp/tests/metadata.rs` | Перевіряє формат, завантажувач, список застосунків, пакувальник і підпис | Якщо `cargo` не знайдено: `export PATH="$HOME/.cargo/bin:$PATH"` |
| `cargo test -p dev-sim --test e2e` | `tools/sim/tests/e2e.rs` | Перевіряє весь шлях застосунку в симуляторі | Після змін у форматі або завантажувачі |
| `rg -n -e intent_open -e resource_read -e resource_size os apps` | `os/abi/src/sysapi.rs` | Показує, чи з'явилися інтенти й читання ресурсів | Порожній результат означає, що це досі план |
| `rg -n -e _arena -e _stack_size vendor/ergo/e281 -g '*.x'` | `vendor/ergo/e281/map.x`, `vendor/ergo/e281/memory.x` | Показує розміри пам'яті застосунків і стека | `soc:sc6531e`; звичайний і пробний образи відрізняються |

## Languages
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `make lang` | `tools/mkapp/src/lang.rs` | Збирає `build/lang/*.lng` з `lang/*.txt` | Відхиляє зайві чи пропущені `{}`, дублікати, літери поза шрифтом, пакет понад `LANG_MAX` |
| `make input` | `tools/mkapp/src/input.rs` | Збирає `build/input/*.inp` | Файл на 512 байтів = без T9: немає `lang/words/<code>.txt` |
| `cargo test -p sc-shell --test lang` | `os/shell/tests/lang.rs` | Перевіряє завантаження пакетів і повноту перекладів | Після зміни будь-якого тексту оболонки |
| `cargo test -p sc-kernel --test input` | `os/kernel/tests/input.rs` | Перевіряє розкладки, T9 і вибір без картки | Після змін у введенні або `lang/input/` |
| `cargo run -p sc-shell --example preview -- <outdir> build/lang/<code>.lng` | `os/shell/examples/preview.rs` | Малює екрани оболонки у PPM | `<outdir>` має існувати; шукати обрізані тексти |
| `rg -n -e LANG_MAX -e LANG_VERSION -e INPUT_VERSION -e INPUT_HEADER os/abi/src` | `os/abi/src/lang.rs`, `os/abi/src/input.rs` | Показує чинні межі й версії форматів | Звіряти з документацією |

## USB Debug
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `(cd tools/debug && python3 -B -m unittest test_debug)` | `tools/debug/test_debug.py`, `tools/debug/loader.py` | Перевіряє злиття образу, заборону повторного запису й сценарії | Телефон не потрібен |
| `cargo test -p sc-usb-msc --test console` | `os/usb-msc/tests/console.rs`, `os/platform/sc6531/src/usb/debug.rs` | Перевіряє консоль на імітації регістрів | Після змін у командах або списку регістрів |
| `rg -n -F -e '.request(' tools/debug/e281.py tools/debug/ram.py` | `tools/debug/e281.py`, `tools/debug/ram.py` | Показує, які команди надсилає комп'ютер | Номери мають збігатися з `match req[4]` у `debug.rs` |
| `rg -n -e MSC_OWNS_USB -e 'usb::restart' -e 'usb::detach' os -g '*.rs'` | `os/platform/sc6531/src/usb.rs`, `os/platform/sc6531/src/periph.rs` | Показує, хто забирає USB-контролер і хто повертає | Канон: `usb.controller_owner` |
| `rg -n -e 'const WDG' -e 'const LOCK' -e 'const LOAD_' -e 'const MODULE_EN0' -e 'const RTC_CLK_EN0' os/platform/sc6531/src/watchdog.rs` | `os/platform/sc6531/src/watchdog.rs` | Показує адреси watchdog | `soc:sc6531e`; канон: `watchdog.adi_map` |
| `rg -n -e '@0003389e' -e '@000333a8' -e '@000337a8' -e '@00033bc4' vendor/ergo/e281/re/ps.S` | `vendor/ergo/e281/re/ps.S` | Показує запуск USB і регістр його живлення у вендора | `soc:sc6531e` |
| `shasum -a 256 "${UNIFLASH_DIR:-$HOME/Downloads/uniflash-master}"/{unicmd.py,fdls/sc6531efm_generic_0x*}` | `tools/debug/loader.py` | Показує хеші завантажувачів | Мають збігатися з `FDLS` і `dependencies` у `loader.py` |
| `tools/e281 build` | `tools/debug/e281.py` | Збирає debug-прошивку в `build/debug/<id>/` | Телефон не потрібен; збільшує номер збірки |
| `tools/e281 run regs:usb shot` | `tools/debug/e281.py` | Читає стан USB і робить знімок екрана | Потрібен телефон із debug-збіркою; flash не змінює |
| `tools/e281 verify --manual <id>` | `tools/debug/loader.py` | Порівнює flash зі збереженим образом | Потрібен телефон; лише читає. Канон: `flash.write_confirm` |

## System API
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `cargo test -p sc-abi -p sc-kernel -p sc-sdk` | `os/abi/src/sysapi.rs`, `os/kernel/src/shims.rs`, `os/sdk/src/lib.rs` | Перевіряє таблиці, ядро й обгортку | Після змін у викликах; далі запустити `e2e` з розділу Caviar |
| `rg -n -e 'pub [a-z_]+: extern' os/abi/src/sysapi.rs` | `os/abi/src/sysapi.rs` | Показує всі виклики `SysApi` та `UiApi` за порядком | Нові поля лише в кінці своєї таблиці; канон: `sysapi.table` |
| `rg -n -F -e 'SysApi {' os apps tools -g '*.rs'` | `os/kernel/src/shims.rs`, `apps/gb/src/lib.rs` | Знаходить місця, де таблицю заповнюють повністю | Після додавання виклику змінити обидва |
| `rg -n -e app_perms os/kernel/src/shims.rs` | `os/kernel/src/shims.rs` | Показує, які виклики перевіряють дозвіл | Канон: `cvr.permissions` |
| `rg -n -e EV_QUIT os/kernel/src/lib.rs` | `os/kernel/src/lib.rs` | Показує, коли ОС просить застосунок завершитися | End або вхідний дзвінок |
| `rg -n -A3 -e 'fn append' os/fat/src/write.rs tools/sim/src/lib.rs` | `os/fat/src/write.rs`, `tools/sim/src/lib.rs` | Порівнює додавання до файлу на телефоні й у симуляторі | Поведінка різна; канон: `file.append` |

## 3D Engine
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `cargo test -p sc-3d` | `os/engine3d/src/lib.rs`, `os/engine3d/src/mesh.rs`, `os/engine3d/src/raster.rs` | Перевіряє математику, моделі, растеризатор, відсікання, туман і написи | Після будь-яких змін у рушії |
| `cargo test -p app-racer -p app-demo3d` | `apps/racer/src/game.rs`, `apps/demo3d/src/lib.rs` | Перевіряє застосунки, які малюють рушієм | Після змін у рушії |
| `RACER_PPM=/tmp/r.ppm RACER_FRAMES=700 RACER_FULL=1 cargo test -p app-racer dump_frame` | `apps/racer/src/game.rs` | Зберігає кадр гри як картинку | Без `RACER_FULL` - половинний розмір |
| `BENCH_SHOTS=/tmp/b cargo test --release -p app-demo3d scenes_grow` | `apps/demo3d/src/lib.rs` | Зберігає кадри семи сцен бенчмарка | Тека має існувати; назва кадру: розмір і сцена, навантаження, час |
| `make apps APPS= FAST_APPS="racer demo3d"` | `Makefile`, `tools/mkapp` | Збирає 3D-застосунки й показує `RAM for image` | Порівняти з ареною; канон: `engine3d.app_ram` |
| `rg -n -e 'const MAX' -e 'const NEAR' -e 'const STRIP' os/engine3d/src` | `os/engine3d/src/mesh.rs`, `os/engine3d/src/raster.rs` | Показує межі сховища, моделі та кадру | Звіряти з `docs/dist/3D.ai.md` |
| `rg -n -F -e '.scaled(' os apps -g '*.rs'` | `os/engine3d/src/math.rs` | Шукає масштабовані матриці | Порожній результат - норма: `draw` їх не підтримує |
| `rg -n -F -e 'engine3d/src' vendor -g '*.rs'` | `vendor/ergo/e281-hook/src/main.rs` | Показує, хто підключає файли рушія напряму | Перед перенесенням або зміною `font.rs` |

## UX / Input
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `cargo test -p sc-shell -p sc-appmgr -p sc-kernel` | `os/shell/src/lib.rs`, `os/appmgr/src/lib.rs`, `os/kernel/src/lib.rs` | Перевіряє екрани, порядок меню та доставку клавіш | Після змін у клавішах, меню або сповіщеннях |
| `(cd tools/sim && cargo test --test e2e)` | `tools/sim/tests/e2e.rs` | Проходить сценарії користувача в симуляторі | Не замінює перевірку на телефоні |
| `cargo run -q -p sc-shell --example preview -- <DIR>` | `os/shell/examples/preview.rs` | Зберігає основні екрани як картинки `.ppm` | Після змін у вигляді; `<DIR>` - поза репозиторієм |
| `cargo run -q -p dev-sim -- --sdcard <DIR> --keys wait2000,pressstar,presspound,releasestar,releasepound,wait300,0,wait300,6,wait500,snap --out <OUT>` | `tools/sim` | Перевіряє швидкий набір, коли `*` ще не відпущено | Обидві теки - поза репозиторієм, `<DIR>` має існувати. Знімок - `<OUT>/snap0.png`: має бути `*#06`; клавіші виклику в сценаріях немає |
| `rg -n -e REPEAT_DELAY_MS -e REPEAT_MS -e LONG_PRESS_MS os/shell/src/runner.rs` | `os/shell/src/runner.rs` | Показує час утримання та автоповтору | Звіряти з `docs/dist/UX.ai.md` |
| `rg -n -F -e 'key::STAR' -e 'screenshot(' -e 'EXT_A' os/shell/src/runner.rs` | `os/shell/src/runner.rs` | Показує обробку скорочень і клавіші FM | Прапорець `-F` потрібен через дужку |
| `rg -c 'key::STAR' apps` | `apps` | Показує застосунки з власною дією на `*` | Перед зміною скорочень; канон: `input.star_chord` |
| `rg -n -e 'EV_QUIT' -e 'EV_KEY_UP' os/kernel/src/lib.rs` | `os/kernel/src/lib.rs` | Показує, як ядро передає End | Канон: `input.end_key` |
| `rg -n -F 'NoticeKind::' os/shell/src` | `os/shell/src/home.rs`, `os/shell/src/runner.rs` | Показує, що створює та прибирає сповіщення | Перед додаванням нового виду |
| `rg -n -e 'MENU.IDX' -e saved_order -e 'fn tile_hash' os/appmgr/src os/shell/src` | `os/appmgr/src/lib.rs`, `os/shell/src/settings.rs`, `os/shell/src/launcher.rs` | Показує обидва джерела порядку меню | Канон: `launcher.order` |
| `rg -n KPD os/platform/sc6531/src/periph.rs` | `os/platform/sc6531/src/periph.rs` | Показує регістри клавіатури | `soc:sc6531e` |
| `rg -n -e KEYMAP -e EXT_A -e EXT_B vendor/ergo/e281/src/main.rs` | `vendor/ergo/e281/src/main.rs` | Показує розкладку клавіш E281 | Для іншого телефона - його власний файл |
| `rg -n -e '@0003166c' -e '@0003170a' -e '@000314c6' -e '@000317be' vendor/ergo/e281/re/ps.S` | `vendor/ergo/e281/re/ps.S` | Знаходить налаштування та читання клавіатури в заводській прошивці | `soc:sc6531e` |

## Power
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `rg -n -e 'const WR_PROT' -e 'const POWER_PD_SW' -e 'const RTC_SPARE' -e RTC_UPDATE_MS os/platform/sc6531/src/power.rs` | `os/platform/sc6531/src/power.rs` | Показує регістри вимкнення й будильника | `soc:sc6531e` |
| `rg -n -e 'fn nap_ms' -A10 os/platform/sc6531/src/periph.rs` | `os/platform/sc6531/src/periph.rs` | Показує, що скорочує крок сну до 4 мс | Новий драйвер, який живиться з циклу подій, треба додати сюди |
| `rg -n -e 'irq::attach' -e 'irq::masked' os/platform/sc6531/src` | `os/platform/sc6531/src/irq.rs` | Знаходить обробники й місця з маскою | Канон: `irq.handler_rules` |
| `rg -n -e '@00000a14' -e '@0000e0c4' -e '@00031f94' -e '@00031d96' -e '@00011a38' vendor/ergo/e281/re/ps.S` | `vendor/ergo/e281/re/ps.S` | Показує вимкнення, будильник, глибокий сон і порожню зміну частоти у вендора | `soc:sc6531e` |
| `cargo test -p sc-kernel --test powerbank` | `os/kernel/tests/powerbank.rs` | Перевіряє правила повербанка й вимкнення під час роботи застосунку | Після змін у `next_event` або правилах |
| `rg -n -e power_bank_set -e POWER_BANK_GPIO os vendor -g '*.rs'` | `os/kernel/src/powerbank.rs`, `os/platform/sc6531/src/board.rs` | Показує всіх, хто чіпає пін повербанка | Канон: `powerbank.pin` |
| `tools/e281 run regs:reset` | `tools/debug/e281.py` | Читає причину старту телефона | Потрібен телефон із debug-збіркою |

## Memory
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `ls build/bt/blob_a.bin build/bt/blob_b.bin build/dsp/patch.bin` | `os/platform/sc6531/build.rs` | Перевіряє, чи є локальні блоби | **Перед кожним випуском**; канон: `build.local_blobs` |
| `arm-none-eabi-size -A build/target/thumbv5te-none-eabi/release/e281` | `vendor/ergo/e281/map.x` | Показує заповнення секцій | Після `make fw`; без секції `.bt_image` у збірці немає Bluetooth |
| `arm-none-eabi-nm -S --size-sort -C build/target/thumbv5te-none-eabi/release/e281 \| grep -i ' [bd] ' \| tail -30` | `os/platform/sc6531/link.x` | Показує найбільші статичні буфери | |
| `python3 -B tools/ramgaps.py build/target/thumbv5te-none-eabi/release/e281` | `vendor/ergo/e281/map.x` | Карта RAM цієї збірки, розмір арени й дірки | Код 1, якщо дірок понад 1 КіБ |
| `SELFTEST=1 tools/os_bench.sh check` | `os/platform/sc6531/src/mem.rs` | Звіряє `memcpy`, `memset`, `memcmp` на асемблері з простими циклами | Не для вимірювання часу |

## Native UI
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `cargo test -p sc-nui -p losos-wallpaper` | `os/nui/src/lib.rs`, `ext/wallpapers/engine/tests/frames.rs` | Перевіряє рендерер і рівність кадрів двох реалізацій шпалер | Після змін у малюванні |
| `make ui-preview` | `os/shell/examples/preview.rs` | Зберігає екрани в `build/ui-preview` | Порівняти до і після |
| `tools/os_bench.sh <TAG> [hot]` | `tools/os_bench.sh` | Запускає UI benchmark в емуляторі, результат `build/osbench/<TAG>.png` | Лише для порівняння двох збірок |
| `python3 tools/os_profile.py build/osbench/<TAG>.hot build/osbench/<TAG>.elf` | `tools/os_profile.py` | Частка процесора за функціями | Після `os_bench.sh <TAG> hot` |
| `rg -n -e 'const NODES' -e 'const ARENA' -e 'const ANIMS' -e 'const DIRTY' os/nui/src/tree.rs` | `os/nui/src/tree.rs` | Показує межі дерева | Канон: `ui.pools` |
| `python3 tools/gen_fonts.py > os/nui/src/fontdata.rs` | `os/nui/fonts` | Перегенеровує значки | Після зміни `sym.rs` |
| `python3 tools/logo_to_splash.py <logo.png> --edge` | `os/gfx/assets/splash.bin` | Перегенеровує заставку; світле тло вирізає сам, `--edge` обводить темний контур | Нинішню зроблено з `--edge` |

## Bring-up
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `make flash-bringup` | `vendor/ergo/e281/src/bin/bringup.rs` | Збирає `build/flash_bringup.bin` | Телефон не потрібен |
| `make emu-bringup` | `vendor/ergo/e281/src/bin/bringup.rs` | Проганяє його в емуляторі | Не доводить, що PSRAM налаштовано |
| `make plan-bringup` | `tools/mkapp/src/main.rs` | Показує змінені сектори проти стоку | Нічого не записує; файли діапазонів не прошивати |
| `rg -n -F -e 'pub const HOOK' -e 'B_0X564' tools/mkapp/src/flash.rs` | `tools/mkapp/src/flash.rs` | Показує місце переходу | Канон: `boot.nor_hook` |
| `tools/flash.sh <IMAGE>` | `tools/flash.sh` | **Записує** повний образ без резервної копії | Лише після явної згоди; краще `tools/e281 flash --write` |

## OS Update
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `python3 -B -m unittest discover -s tools/update` | `tools/update/test_slots.py` | Перевіряє модель A/B: втрата живлення, пошкоджений образ, втрата журналу | Модель, не драйвер |
| `wc -c build/e281.bin` | `Makefile` | Порівняти з 983040, розміром запланованого слота | Більше: план A/B не діє |
| `rg -n -e 'const REGION' -e 'const SLOTS' os/platform/sc6531/src/nor.rs os/hal/src/records.rs` | `os/platform/sc6531/src/nor.rs`, `os/hal/src/records.rs` | Показує, куди ОС може писати | Канон: `flash.os_records` |

## Tools
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `(cd tools/debug && python3 -B -m unittest discover)` | `tools/debug/test_debug.py`, `tools/debug/test_ram.py` | Перевіряє інструменти для телефона | Телефон не потрібен |
| `cargo test -p mkapp -p sc-fat -p sc-hal` | `tools/mkapp`, `os/fat`, `os/hal` | Перевіряє пакувальник, файлову систему, записи у flash і JPEG | |
| `make emu-shot` | `Makefile` | Запускає прошивку в емуляторі, знімок `build/shot.png` | |
| `tools/emu_keys.sh <SD.img> <SECS> <OUT.png> "ok@4 d@6"` | `tools/emu_keys.sh` | Клавіші за часом і знімок | Спершу `make flash-emu` |
| `tools/e281 run key:end wait:50 key:soft_l wait:300 shot` | `tools/debug/e281.py` | Відкриває меню на телефоні й робить знімок | Потрібен телефон із debug-збіркою |
| `rg -n 'name: "' os/shell/src/menus.rs` | `os/shell/src/menus.rs` | Показує порядок налаштувань для сценаріїв | |

## Emulators
| Команда | Посилання | Опис | Нотатки |
|---|---|---|---|
| `cargo test -p sc-gb -p sc-nes` | `apps/gb/core/tests`, `apps/nes/core/src` | Перевіряє обидва ядра | ROM тестів Blargg не входять у репозиторій |
| `tools/gb_bench.sh <ROM> [SECS]` | `tools/gb_bench.sh` | Міряє швидкість GB в емуляторі | Знімок `build/gbbench/shot.ppm` |
| `tools/gb_ab.sh <ROM> <BASELINE_ppu.rs>` | `tools/gb_ab.sh` | Порівнює два варіанти PPU | Підміняє `ppu.rs`; після переривання `git diff` |
