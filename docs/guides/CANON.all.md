## Audio
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `audio.dma_channels` | `linear_one_shot_no_ring` | `soc:sc6531e` | `canonical` | ch4->DA0, ch3->DA1; апаратний ring/wrap дає wrap error. Ref: `os/platform/sc6531/src/audio.rs` |
| `audio.adi_bus` | `16bit_via_adi_fifo_0x8200_1xxx` | `soc:sc6531e` | `canonical` | Регістри 0x8200_1xxx не є звичайним 32-бітним MMIO. Ref: `hw::adi_read/adi_write` |
| `audio.dcache_clean` | `clean_dcache_before_dma` | `soc:all` | `canonical` | Обов'язково очищати D-cache перед стартом DMA з PSRAM. |

## Store
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `store.release_feature` | `enabled_by_make_fw` | `soc:sc6531e` | `canonical` | `fw-emu` і `fw-debug` збираються без Caviar. Ref: `Makefile` |
| `store.package_signature` | `ed25519_over_sha256_prefixed` | `soc:all` | `canonical` | Префікс "caviar app 1\0"; список не підписаний. Ref: `os/store/src/lib.rs` |
| `store.list_limits` | `46_apps_12KiB` | `soc:all` | `canonical` | Понад межу весь список відхиляється; пакувальник і телефон мають зважати на ті самі числа. Ref: `os/store/src/list.rs` |
| `https.memory` | `shares_camera_frame_buffer` | `soc:sc6531e` | `canonical` | Завантаження і камера взаємовиключні. Ref: `os/platform/sc6531/src/net.rs` |

## RAM boot
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `boot.nor_hook` | `0x90b34 -> sc_boot_entry; 0x90c14 b 0x564 -> b 0x100000` | `soc:sc6531e` | `canonical` | ОС стартує власним кодом: перша інструкція обробника скидання веде в `boot.rs`, який сам налаштовує такти й PSRAM. Перехід за `0x90c14` потрібен образам без власного старту (bring-up): він стоїть після стокового налаштування, а раніша точка (0x90bd4) лишала PSRAM неналаштованою. Ref: `tools/mkapp/src/flash.rs`, `os/platform/sc6531/src/boot.rs` |
| `ramboot.trial_region` | `same_image_linked_at_0x00100000_shown_from_PSRAM` | `soc:sc6531e` | `canonical` | Пробна збірка - це той самий образ, що й для флешки: MMU показує його копію в кінці арени замість NOR. Адреса й межа 2 MiB мають збігатися в приймачі та інструментах. Ref: `os/ramboot/src/lib.rs`, `os/platform/sc6531/src/cpu.rs`, `tools/debug/ram.py` |
| `ramboot.signature` | `ed25519(sha256(header56 + image))` | `soc:sc6531e` | `canonical` | Доповнення кадрів нулями не хешується; розбіжність між комп'ютером і резидентом означає відмову прийняти образ. Ref: `os/ramboot/src/lib.rs` |

## Caviar
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `cvr.format` | `CAVR_v1_header32_no_offsets` | `soc:all` | `canonical` | Секції йдуть підряд, зміщень у заголовку немає; зміна порядку ламає всі наявні пакети. Ref: `os/abi/src/header.rs` |
| `cvr.executable` | `pie_at_0_relative_relocs_lzma_crc32` | `soc:all` | `canonical` | Завантажувач додає базу до адрес, тож формат не залежить від карти пам'яті; CRC не охоплює релокації та ресурси. Ref: `os/kernel/src/loader.rs` |
| `cvr.permissions` | `0_display.direct_1_camera_2_bluetooth_3_microphone` | `soc:all` | `canonical` | Номери бітів записані в пакетах, їх не можна перепризначати; невідомий біт робить пакет недійсним. Ref: `os/abi/src/header.rs` |
| `cvr.duplicate_id` | `newest_then_firmware_then_smallest_name` | `soc:all` | `canonical` | Визначає, яка копія застосунку запуститься, коли він є і в прошивці, і на картці. Ref: `os/appmgr/src/lib.rs` |
| `cvr.lzma_block` | `0x20e00000_align32_first_byte_0x5a` | `soc:sc6531e` | `canonical` | Джерело, приймач і місце для виходу вирівняні на 32 байти; після помилки блок треба скинути, далі працює програмне розпакування. Ref: `os/platform/sc6531/src/lzma.rs` |

## Languages
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `lang.pack_max` | `20KiB_whole_pack_in_ram` | `soc:all` | `canonical` | Межа і для пакувальника, і для статичного буфера оболонки; 16 KiB у старих документах застаріло. Ref: `os/abi/src/lang.rs` |
| `lang.text_key` | `fnv1a32_of_english_text` | `soc:all` | `canonical` | Зміна англійського тексту ламає його переклад у всіх пакетах, також на картках. Ref: `os/abi/src/lang.rs` |
| `input.saved_code` | `4_bytes_bit7_of_last_is_t9` | `soc:all` | `canonical` | Код спільний для ядра, оболонки й файлу налаштувань; зміна в одному місці скидає вибір користувача на англійську. Ref: `os/kernel/src/input.rs`, `os/shell/src/settings.rs` |

## USB Debug
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `usb.controller_owner` | `one_owner_msc_or_console` | `soc:sc6531e` | `canonical` | Контролер один: накопичувач забирає його через `MSC_OWNS_USB`, після сеансу консоль стартує заново. Новий USB-режим без цієї передачі зіб'є обидва. Ref: `os/platform/sc6531/src/usb.rs`, `os/platform/sc6531/src/periph.rs` |
| `watchdog.adi_map` | `0x82001040_lock_0x82001060_load_high_first` | `soc:sc6531e` | `canonical` | `0x82001480/84/88` - живлення USB і камери, а не watchdog: стара карта писала туди. Якщо записати молодшу половину першою, лічильник стартує приблизно на 36 годин. Ref: `os/platform/sc6531/src/watchdog.rs` |
| `flash.write_confirm` | `full_readback_only_never_rewrite` | `soc:sc6531e` | `canonical` | `END 0xa4` не доводить успіх. Після тайм-ауту дозволено лише читання й порівняння: повторний запис за невідомого стану flash може знищити завантажувальну ділянку. Ref: `tools/debug/loader.py` |

## System API
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `sysapi.table` | `v1_exact_match_append_only_size_gated` | `soc:all` | `canonical` | Зміна порядку або сигнатури ламає всі зібрані застосунки, бо вони викликають функції за місцем у таблиці. Новий виклик додають у кінець, а в `apps/gb` оновлюють власну повну таблицю. Ref: `os/abi/src/sysapi.rs`, `os/kernel/src/shims.rs`, `apps/gb/src/lib.rs` |
| `sysapi.app_memory` | `arena_2MiB_trial_1.4MiB_stack_128KiB_shared` | `soc:sc6531e` | `canonical` | Стек спільний з ОС, купи немає; 32 KiB у старому документі застаріло. На іншому SoC розміри задає його лінкер, тож великий застосунок може не вміститися. Ref: `vendor/ergo/e281/map.x` |
| `file.append` | `existing_file_only` | `soc:all` | `canonical` | Драйвер FAT повертає `NotFound`, якщо файлу немає; коментар в ABI обіцяє створення, і симулятор справді створює. Застосунок, перевірений лише в симуляторі, на телефоні втратить запис, тож спершу потрібен `write_file`. Ref: `os/fat/src/write.rs`, `os/abi/src/sysapi.rs`, `tools/sim/src/lib.rs` |

## 3D Engine
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `engine3d.number_format` | `pos_q16_matrix_q14_turn_4096` | `soc:all` | `canonical` | Застосунки самі рахують позиції, кути й фізику в цих одиницях, тож зміна в рушії мовчки зламає їх усі. Ref: `os/engine3d/src/math.rs` |
| `engine3d.app_ram` | `446KiB_static_per_app` | `soc:all` | `canonical` | Рушій лежить в арені кожного 3D-застосунку, більшість займають кадр і глибина 240x320. На SoC з меншою ареною або більшим екраном застосунок може не вміститися. Ref: `os/engine3d/src/lib.rs`, `vendor/ergo/e281/memory.x` |

## UX / Input
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `input.star_chord` | `shell_only_star_on_release` | `soc:all` | `canonical` | Застосунки отримують клавіші напряму від ядра й мають власні дії на `*` та `#`, тож глобальне скорочення зламає їх. В оболонці `*` спрацьовує після відпускання або коли натиснуто клавішу поза скороченням. Ref: `os/shell/src/runner.rs` |
| `input.end_key` | `EV_QUIT_on_press_EV_KEY_UP_on_release` | `soc:all` | `canonical` | Натискання End ніколи не приходить як `EV_KEY_DOWN`; застосунок, який на нього чекає, не закриється. Вхідний дзвінок теж надсилає `EV_QUIT`. Новий порт має позначити свою клавішу End, інакше вийти із застосунку буде нічим. Ref: `os/kernel/src/lib.rs` |
| `launcher.order` | `MENU.IDX_then_48_name_hashes` | `soc:all` | `canonical` | Порядок меню лежить у `/apps/MENU.IDX`, а без нього береться з 48 хешів назв у налаштуваннях. План зі списком id застосунків в окремому записі застарів. Перейменування застосунку скидає його збережене місце. Ref: `os/appmgr/src/lib.rs`, `os/shell/src/launcher.rs` |

## Power
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `irq.handler_rules` | `no_adi_quiet_own_line` | `soc:sc6531e` | `canonical` | Доступ до аналогової частини складається з команди й читання, тож обробник посеред них зіпсує чужу операцію. Лінії рівневі: якщо обробник не зніме свою, переривання повторюватиметься без кінця. Стосується кожного нового драйвера. Ref: `os/platform/sc6531/src/irq.rs`, `os/platform/sc6531/src/hw.rs` |
| `powerbank.pin` | `gpio18_bank1_bit2_active_high_low_at_boot` | `soc:sc6531e` | `canonical` | Вмикає перетворювач USB-A на E281; підтверджено на телефоні. Пін має бути низьким після старту, на екрані збою й перед вимкненням, інакше батарея розряджається без нагляду. Вмикати лише через `System::set_power_bank`: тільки він стежить за зарядом. На іншій платі пін інший. Ref: `os/platform/sc6531/src/board.rs`, `os/kernel/src/powerbank.rs` |
| `power.wake_timer` | `system_timer_alarm_intc0_line_24` | `soc:sc6531e` | `canonical` | Таймер 0 на E281 не має такту, хоч емулятор його імітує: код, перевірений лише там, на телефоні не прокинеться з `WFI`. Таймер спільний для сну й фонової роботи модему. Ref: `os/platform/sc6531/src/sleep.rs`, `os/platform/sc6531/src/task.rs` |

## Memory / Flash
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `image.cold_code` | `nor_never_during_nor_write` | `soc:sc6531e` | `canonical` | Холодний код виконується прямо з флешки, а під час стирання й запису вона не читається. Виклик звідти посеред запису зупинить телефон. Нову секцію в `.cold` додають лише з цією перевіркою. Ref: `vendor/ergo/e281/cold.x`, `os/platform/sc6531/src/nor.rs` |
| `flash.os_records` | `0x390000..0x3a0000_only_os_writable` | `soc:sc6531e` | `canonical` | Єдиний діапазон, куди пише сама ОС: налаштування, контакти, SMS. Вище лежать калібрування й IMEI, які не відновити. Розмітка оновлення не може займати ці адреси. Ref: `os/platform/sc6531/src/nor.rs`, `os/hal/src/records.rs` |
| `build.local_blobs` | `missing_bt_or_dsp_drops_feature_silently` | `soc:sc6531e` | `canonical` | Без `build/bt` чи `build/dsp/patch.bin` збірка успішна, але Bluetooth або модем не працюють, а лінкер викидає їхній код. `check-release` цього не ловить, а розміри такої збірки занижені. Ref: `os/platform/sc6531/build.rs`, `os/platform/sc6531/src/bt.rs`, `os/platform/sc6531/src/dsp.rs` |

## Native UI
| Ключ | Значення | Платформа (`soc:*`) | Статус | Розширена нотатка (UA) |
|---|---|---|---|---|
| `ui.pools` | `272_nodes_8KiB_text_96_anims_silent_drop` | `soc:all` | `canonical` | Пам'ять спільна для оболонки й застосунків. Понад межу віджети просто не з'являються, без помилки, тож складний екран може втратити частину себе. Старе число 256 застаріло. Ref: `os/nui/src/tree.rs` |
