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
| `DEMO3D_PPM=/tmp/d.ppm DEMO3D_T=4000 cargo test -p app-demo3d dump_frame` | `apps/demo3d/src/lib.rs` | Зберігає кадр тестової сцени як картинку | `DEMO3D_T` - час сцени в мілісекундах |
| `make apps APPS= FAST_APPS="racer demo3d"` | `Makefile`, `tools/mkapp` | Збирає 3D-застосунки й показує `RAM for image` | Порівняти з ареною; канон: `engine3d.app_ram` |
| `rg -n -e 'const MAX' -e 'const NEAR' -e 'const STRIP' os/engine3d/src` | `os/engine3d/src/mesh.rs`, `os/engine3d/src/raster.rs` | Показує межі сховища, моделі та кадру | Звіряти з `docs/dist/3D.ai.md` |
| `rg -n -F -e '.scaled(' os apps -g '*.rs'` | `os/engine3d/src/math.rs` | Шукає масштабовані матриці | Порожній результат - норма: `draw` їх не підтримує |
| `rg -n -F -e 'engine3d/src' vendor -g '*.rs'` | `vendor/ergo/e281-hook/src/main.rs` | Показує, хто підключає файли рушія напряму | Перед перенесенням або зміною `font.rs` |
