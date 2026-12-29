import { IDS, Phone, Trouble, installed, ours, profile, ready, recognise, restored, same } from './phone.js';
import de from './lang-de.js';
import es from './lang-es.js';
import pl from './lang-pl.js';
import { RECEIVER, firmware, imeis, isImei, knows, share } from './share.js';

const T = {
  uk: {
    title: 'Встанови LOSOS на свій телефон', lead: 'Без програм і команд: лише кабель і цей браузер.',
    preview: 'Рання версія: вона робить копію телефона й показує, чи він підійде. На телефон вона нічого не записує.',
    s1: 'Вимкни телефон, вийми батарею на 5 секунд і постав назад.', s2: 'Натисни «Підключити телефон». Відкриється маленьке вікно, воно чекатиме.',
    s3: 'Тримай клавішу, яка світиться на малюнку, і встав кабель. Коли у вікні з’явиться телефон, вибери його.', s3b: 'На це є близько 15 секунд, далі телефон вийде з режиму.',
    go: 'Підключити телефон', again: 'Спробувати ще раз', key: 'Клавіша, яку тримати', keyhint: 'У різних телефонів вона різна. Не спрацювала — вибери наступну.',
    file: 'Уже маю копію телефона', cable: 'USB-C у телефоні? Бери кабель USB-A – USB-C, з C–C деякі телефони не працюють.',
    working: 'Копіюю телефон', hold: 'Клавішу можна відпустити. Не виймай кабель.', hello: 'Знайомлюся з телефоном…', look: 'Дивлюся, що всередині…',
    saved: 'Копію збережено в «Завантаження»', savedwhy: 'Це єдиний спосіб повернути все як було. У ній можуть бути твої контакти та IMEI, тож нікому її не надсилай.',
    yes: 'Цей телефон підходить', yestext: 'Усе потрібне для LOSOS знайдено. Встановлення з’явиться на цій сторінці, щойно ми перевіримо запис.',
    no: 'Цей телефон ще не підтримується', notext: 'Ми лише прочитали його будову й нічого не змінили. Ось що заважає:',
    m_start: 'не знайдено, звідки починається його програма', m_pins: 'не знайдено, як з’єднані деталі', m_keys: 'не знайдено розкладку клавіш', m_panel: 'не знайдено екран',
    m_panel_commands: 'не вдалося зрозуміти, як вмикати екран', m_screen_size: 'LOSOS намальований для екранів 240×320, 128×160, 120×160 і 160×128, а тут може бути інший',
    flash: 'Пам’ять', screen: 'Екран', oneof: 'один із', keys: 'Клавіші', found: 'знайдено', extra: 'додаткових', boot: 'Клавіша для підключення', nokey: 'невідома', mb: 'МБ', call: 'зелена', ok: 'центральна', soft_left: 'ліва верхня', soft_right: 'права верхня',
    profile: 'Зберегти опис телефона', profilewhy: 'Допоможи додати свою модель: у цьому файлі лише будова телефона, без особистих даних.',
    end: 'Готово. Від’єднай кабель, вийми й постав батарею: телефон увімкнеться як завжди.',
    try: 'Перевірити, чи запуститься', trywhy: 'LOSOS на хвилину ввімкне пам’ять, екран і клавіші цього телефона. У телефоні нічого не зміниться.',
    trial: 'Пробний запуск', t_ram: 'Оперативна пам’ять', t_panel: 'Екран', t_panel2: 'Другий екран', t_keys: 'Клавіші', t_sound: 'Звук', t_wait: 'перевіряю…', t_ok: 'працює',
    ram_bad: 'читається з помилками', ram_new: 'незнайома мікросхема', panel_new: 'не впізнано, тому ми його не вмикали', see: 'Що зараз на головному екрані телефона?', see2: 'А на другому, малому екрані? Він може бути зовні, на кришці.',
    see_yes: 'Кольорові смуги', see_odd: 'Щось, але не так', see_glow: 'Світиться, але порожній', see_no: 'Зовсім чорний', seeagain: 'Пробую ввімкнути світло інакше. А тепер?', glows: 'світиться, але без картинки', odd: 'вмикається, але картинка неправильна', dark: 'не ввімкнувся',
    press: 'Натисни на телефоні кожну клавішу, також бокові та ввімкнення (коротко). Натиснуті світяться на малюнку.', pressed: 'натиснуто', which: 'Цієї клавіші ми не знаємо. Що це?', volume_up: 'Гучність +', volume_down: 'Гучність −', camera: 'Камера', torch: 'Ліхтарик', lid: 'Кришка', another: 'Інша', enough: 'Це всі клавіші', hearing: 'Слухай телефон: він тихо пищить тричі. Чуєш?', hear_yes: 'Чую', hear_louder: 'Не чую, гучніше', hear_again: 'Повторити', hear_no: 'Пропустити звук', silent: 'не чути', skipped: 'пропущено', stop: 'завершено',
    run: 'Запустити LOSOS зараз', runwhy: 'Без встановлення: система працює лише з оперативної пам’яті. Вийми батарею, і телефон стане таким, як був. Перед запуском вийми SIM-карту.',
    sending: 'Передаю LOSOS у телефон', ran: 'LOSOS запускається', rantext: 'Подивися на телефон: за кілька секунд з’явиться заставка. Від’єднай кабель, якщо хочеш. Дзвінки, камера й Bluetooth на цій моделі поки вимкнені, а звук працює, якщо ти його почув під час перевірки.', ranend: 'Щоб повернути рідну систему, вийми й постав батарею.',
    install: 'Встановити LOSOS', installwhy: 'LOSOS замінить рідну систему. IMEI, калібрування та записи телефона лишаться на місці, а файл копії поверне все як було. Не виймай кабель і батарею кілька хвилин.',
    checking: 'Звіряю копію з телефоном…', writing: 'Записую в телефон', writenote: 'Не виймай кабель і батарею. Якщо зв’язок обірветься, нічого страшного: підключи телефон так само ще раз.', proving: 'Перевіряю записане…',
    installed: 'LOSOS встановлено', installedtext: 'Від’єднай кабель, вийми й постав батарею та ввімкни телефон. Файл копії збережи: з ним ця сторінка поверне рідну систему.', back: 'Рідну систему повернуто', backtext: 'Телефон знову такий, як у копії. Від’єднай кабель, вийми й постав батарею.',
    ours: 'На цьому телефоні вже є LOSOS', ourstext: 'Можливо, запис не завершився. Щоб повернути рідну систему, вибери файл копії цього телефона: phone-backup-….bin у «Завантаженнях».', oldfile: 'Вибрати файл копії', restore: 'Повернути рідну систему', restorewhy: 'Налаштування й контакти, збережені в LOSOS у пам’яті телефона, зникнуть. Не виймай кабель і батарею кілька хвилин.',
    old_bad: 'Це не копія рідної системи.', old_other: 'Ця копія з іншого телефона. Записувати її сюди не можна.', old_ok: 'Копія від цього телефона.',
    e_half: 'Запис обірвався', e_half_t: 'Телефон не зіпсовано: клавіша для підключення працює завжди. Вийми батарею на 5 секунд, підключи його так само й вибери файл копії.', e_locked: 'Пам’ять телефона не дає себе записати', e_locked_t: 'Ми зупинилися й нічого більше не робили. Збережи результат і надішли його нам.', e_worn: 'Одна з ділянок пам’яті не записується', e_worn_t: 'Підключи телефон ще раз і поверни рідну систему з файлу копії.', e_room: 'На цьому телефоні LOSOS не вміщується', e_room_t: 'Телефон не змінено.', e_moved: 'Телефон не збігається з копією', e_moved_t: 'Ми нічого не записали. Вийми батарею на 5 секунд і почни спочатку, щоб зробити нову копію.',
    m_own: 'не знайдено, де лежать його IMEI та калібрування',
    give: 'Допоможи додати свою модель', givewhy: 'Можеш надіслати нам прошивку цього телефона: з неї ми дізнаємося, як він побудований. Це необов’язково.', givepart: 'Контакти, повідомлення й файли сторінка відрізає ще тут, у браузері, а IMEI затирає. Надсилаються програма виробника, калібрування радіо, опис деталей і назва моделі. Копія у твоїх «Завантаженнях» лишається повною.', givepart_u: 'Ми не знайшли, де починаються особисті дані, тому відріжемо останню чверть пам’яті. На відомих нам телефонах усе особисте лежить там, але для цієї моделі певності немає.',
    imei: 'Зітремо твій IMEI', imeiwhy: 'Ось номери, які ми знайшли. Їх видно лише тобі. Порівняй перший із тим, що під батареєю або на коробці.', imeiwhy_u: 'Ми не знайшли, де цей телефон тримає свій IMEI. Впиши його з наліпки під батареєю: ми пошукаємо його в прошивці й зітремо. Він не залишить цієї сторінки. Можна й пропустити.', imeiyes: 'Збігається', imeino: 'Не збігається', imeitype: 'IMEI з наліпки, 15 цифр', imeibad: 'Це не схоже на IMEI: перевір цифри.', imeiaway: 'Такого номера в прошивці немає, тож стирати нічого. Можеш надсилати.', imeiasked: 'Спершу порівняй IMEI.',
    model: 'Марка й модель, як на коробці або під батареєю', givebtn: 'Надіслати прошивку', giving: 'Надсилаю…', given: 'Надіслано. Дякуємо!', notgiven: 'Не вдалося надіслати. Телефона це не стосується, спробуй пізніше.', giveresult: 'Надіслати результат',
    trialend: 'Перевірку закінчено', trialsave: 'Збережи результат і надішли його нам: за ним ми додамо цей телефон. Особистих даних у ньому немає.', trialbtn: 'Зберегти результат',
    e_browser: 'Цей браузер не вміє працювати з USB', e_browser_t: 'Відкрий сторінку в Chrome або Edge на комп’ютері.',
    e_none: 'Телефон не вибрано', e_none_t: 'Якщо він не з’явився у вікні, вийми батарею на 5 секунд і спробуй наступну клавішу: вона вже світиться на малюнку.',
    e_silent: 'Телефон не відповів', e_silent_t: 'Так буває, коли клавішу відпущено зарано або вона не та. Вийми батарею на 5 секунд і спробуй ще раз.',
    e_gone: 'Зв’язок обірвався', e_gone_t: 'Кабель зрушив, або телефон увімкнувся. Вийми батарею на 5 секунд і спробуй ще раз.',
    e_busy: 'Телефон зайнятий іншою програмою', e_busy_t: 'Закрий інші програми й вкладки, які працюють з телефоном. На Windows може бракувати драйвера WinUSB.',
    e_unsteady: 'Пам’ять читається по-різному', e_unsteady_t: 'Копії не можна довіряти, тому ми її не зберегли. Заряди батарею, візьми інший кабель і спробуй ще раз.',
    e_chip: 'У телефоні інший чип', e_chip_t: 'LOSOS працює на SC6531E, а тут щось інше. Телефон не змінено.',
    e_strange: 'Це не схоже на прошивку телефона', e_strange_t: 'Копію прочитано, але ми її не впізнали.', e_other: 'Щось пішло не так', e_other_t: 'Телефон не змінено. Вийми батарею на 5 секунд і спробуй ще раз.',
  },
  en: {
    title: 'Put LOSOS on your phone', lead: 'No programs, no commands: just a cable and this browser.',
    preview: 'Early version: it makes a copy of your phone and shows whether it will fit. It writes nothing to the phone.',
    s1: 'Switch the phone off, take the battery out for 5 seconds and put it back.', s2: 'Press “Connect phone”. A small window opens and waits.',
    s3: 'Hold the key that glows in the picture and plug in the cable. When the phone shows up in the window, choose it.', s3b: 'You have about 15 seconds before the phone leaves this mode.',
    go: 'Connect phone', again: 'Try again', key: 'Key to hold', keyhint: 'It differs from phone to phone. If it does not work, pick the next one.',
    file: 'I already have a copy of my phone', cable: 'USB-C on the phone? Use a USB-A to USB-C cable; some phones do not work with C to C.',
    working: 'Copying your phone', hold: 'You can let go of the key. Leave the cable in.', hello: 'Meeting your phone…', look: 'Looking at what is inside…',
    saved: 'The copy is in your Downloads', savedwhy: 'It is the only way back to how things were. It may hold your contacts and IMEI, so send it to nobody.',
    yes: 'This phone fits', yestext: 'Everything LOSOS needs was found. Installing will come to this page as soon as writing is tested.',
    no: 'This phone is not supported yet', notext: 'We read how it is built and changed nothing. This is what stands in the way:',
    m_start: 'where its software begins was not found', m_pins: 'how its parts are wired was not found', m_keys: 'its key layout was not found', m_panel: 'its screen was not found',
    m_panel_commands: 'how to switch its screen on is unclear', m_screen_size: 'LOSOS is drawn for 240×320, 128×160, 120×160 and 160×128 screens, and this one may be different',
    flash: 'Memory', screen: 'Screen', oneof: 'one of', keys: 'Keys', found: 'found', extra: 'extra', boot: 'Key for connecting', nokey: 'unknown', mb: 'MB', call: 'green', ok: 'centre', soft_left: 'upper left', soft_right: 'upper right',
    profile: 'Save the phone’s description', profilewhy: 'Help us add your model: this file holds only how the phone is built, nothing personal.',
    end: 'Done. Unplug the cable, take the battery out and put it back: the phone starts as always.',
    try: 'Check whether it will start', trywhy: 'For a minute LOSOS switches on this phone’s memory, screen and keys. Nothing in the phone changes.',
    trial: 'Trial start', t_ram: 'Working memory', t_panel: 'Screen', t_panel2: 'Second screen', t_keys: 'Keys', t_sound: 'Sound', t_wait: 'checking…', t_ok: 'works',
    ram_bad: 'reads with errors', ram_new: 'an unknown chip', panel_new: 'not recognised, so we did not switch it on', see: 'What is on the phone’s main screen now?', see2: 'And on the second, small screen? It may be outside, on the lid.',
    see_yes: 'Coloured bars', see_odd: 'Something, but wrong', see_glow: 'It glows, but is empty', see_no: 'All black', seeagain: 'Trying another way to switch the light on. And now?', glows: 'glows, but shows no picture', odd: 'comes on, but the picture is wrong', dark: 'did not come on',
    press: 'Press every key on the phone, those on the side and the power key (briefly) too. The ones you pressed glow in the picture.', pressed: 'pressed', which: 'We do not know this key. What is it?', volume_up: 'Volume +', volume_down: 'Volume −', camera: 'Camera', torch: 'Torch', lid: 'The lid', another: 'Another one', enough: 'That is all the keys', hearing: 'Listen to the phone: it beeps softly three times. Do you hear it?', hear_yes: 'I hear it', hear_louder: 'No, make it louder', hear_again: 'Play it again', hear_no: 'Skip the sound', silent: 'not heard', skipped: 'skipped', stop: 'finished',
    run: 'Start LOSOS now', runwhy: 'Nothing is installed: the system runs from working memory only. Take the battery out and the phone is as it was. Take the SIM card out before you start.',
    sending: 'Sending LOSOS to the phone', ran: 'LOSOS is starting', rantext: 'Look at the phone: the start picture comes in a few seconds. You may unplug the cable. Calls, camera and Bluetooth are off on this model for now; sound works if you heard it during the check.', ranend: 'To get the original system back, take the battery out and put it back.',
    install: 'Install LOSOS', installwhy: 'LOSOS takes the place of the original system. The IMEI, calibration and records of the phone stay where they are, and the backup file brings everything back. Leave cable and battery in for a few minutes.',
    checking: 'Comparing the copy with the phone…', writing: 'Writing to the phone', writenote: 'Leave the cable and the battery in. If the connection breaks, no harm is done: connect the phone the same way again.', proving: 'Checking what was written…',
    installed: 'LOSOS is installed', installedtext: 'Unplug the cable, take the battery out and put it back, and switch the phone on. Keep the backup file: with it this page brings the original system back.', back: 'The original system is back', backtext: 'The phone is again as it is in the copy. Unplug the cable, take the battery out and put it back.',
    ours: 'LOSOS is on this phone already', ourstext: 'Perhaps writing was not finished. To get the original system back, choose the backup file of this phone: phone-backup-….bin in your Downloads.', oldfile: 'Choose the backup file', restore: 'Bring the original system back', restorewhy: 'Settings and contacts that LOSOS keeps in the phone will be gone. Leave cable and battery in for a few minutes.',
    old_bad: 'This is not a copy of an original system.', old_other: 'This copy is of another phone. It must not be written to this one.', old_ok: 'The copy is of this phone.',
    e_half: 'Writing broke off', e_half_t: 'The phone is not broken: the key for connecting always works. Take the battery out for 5 seconds, connect it the same way and choose the backup file.', e_locked: 'The phone’s memory cannot be written', e_locked_t: 'We stopped and did nothing more. Save the result and send it to us.', e_worn: 'One place in the memory cannot be written', e_worn_t: 'Connect the phone again and bring the original system back from the backup file.', e_room: 'LOSOS does not fit on this phone', e_room_t: 'The phone was not changed.', e_moved: 'The phone differs from the copy', e_moved_t: 'We wrote nothing. Take the battery out for 5 seconds and start again to make a new copy.',
    m_own: 'where its IMEI and calibration lie was not found',
    give: 'Help us add your model', givewhy: 'You can send us the firmware of this phone: it tells us how the phone is built. This is up to you.', givepart: 'Contacts, messages and files are cut off here in your browser, and the IMEI is wiped. What is sent: the maker’s software, the radio calibration, the description of the parts and the name of the model. The copy in your Downloads stays whole.', givepart_u: 'We did not find where the personal data begins, so the last quarter of the memory is cut off. On the phones we know everything personal lies there, but for this model we cannot be sure.',
    imei: 'We wipe your IMEI', imeiwhy: 'These are the numbers we found. Only you see them. Compare the first one with that under the battery or on the box.', imeiwhy_u: 'We did not find where this phone keeps its IMEI. Type it from the label under the battery: we will look for it in the firmware and wipe it. It does not leave this page. You may also skip this.', imeiyes: 'It is the same', imeino: 'It is another one', imeitype: 'IMEI from the label, 15 digits', imeibad: 'This does not look like an IMEI: check the digits.', imeiaway: 'That number is not in the firmware, so there is nothing to wipe. You can send it.', imeiasked: 'Compare the IMEI first.',
    model: 'Brand and model, as on the box or under the battery', givebtn: 'Send the firmware', giving: 'Sending…', given: 'Sent. Thank you!', notgiven: 'It could not be sent. This has nothing to do with the phone; try again later.', giveresult: 'Send the result',
    trialend: 'The check is finished', trialsave: 'Save the result and send it to us: with it we can add this phone. It holds nothing personal.', trialbtn: 'Save the result',
    e_browser: 'This browser cannot use USB', e_browser_t: 'Open the page in Chrome or Edge on a computer.',
    e_none: 'No phone was chosen', e_none_t: 'If it did not show up in the window, take the battery out for 5 seconds and try the next key: it glows in the picture already.',
    e_silent: 'The phone did not answer', e_silent_t: 'This happens when the key is let go too early or is the wrong one. Take the battery out for 5 seconds and try again.',
    e_gone: 'The connection broke', e_gone_t: 'The cable moved, or the phone started up. Take the battery out for 5 seconds and try again.',
    e_busy: 'Another program is using the phone', e_busy_t: 'Close other programs and tabs that work with the phone. On Windows the WinUSB driver may be missing.',
    e_unsteady: 'The memory reads differently each time', e_unsteady_t: 'Such a copy cannot be trusted, so it was not saved. Charge the battery, take another cable and try again.',
    e_chip: 'This phone has another chip', e_chip_t: 'LOSOS runs on the SC6531E, and this is something else. The phone was not changed.',
    e_strange: 'This does not look like a phone’s software', e_strange_t: 'The copy was read, but we do not recognise it.', e_other: 'Something went wrong', e_other_t: 'The phone was not changed. Take the battery out for 5 seconds and try again.',
  },
};
const $ = id => document.getElementById(id);
const el = (tag, text, cls) => { const e = document.createElement(tag); e.textContent = text ?? ''; if (cls) e.className = cls; return e; };
Object.assign(T, { pl, de, es });
// from the main page, or as chosen before, or as the browser speaks
const spoken = l => !!l && Object.hasOwn(T, l) && l;
const kept = () => { try { return localStorage.getItem('losos-lang'); } catch { return null; } };
let lang = spoken(new URLSearchParams(location.search).get('lang')) || spoken(kept()) || (navigator.languages ?? []).map(l => l.slice(0, 2)).find(spoken) || 'en';
const t = k => T[lang][k] ?? T.en[k] ?? k;

// ---- the picture: the key to hold glows
const TRY = ['call', 'ok', '*', '0', '#', 'soft_left', 'soft_right', '9', '1'];
let key = 0;
const label = k => T[lang][k] ?? T.en[k] ?? k;
function keys() {
  $('keys').replaceChildren(...TRY.map((k, i) => {
    const b = el('button', label(k));
    b.type = 'button'; b.setAttribute('aria-pressed', i === key);
    b.onclick = () => { key = i; keys(); };
    return b;
  }));
  glow(TRY[key]);
}
function glow(k) {
  for (const g of document.querySelectorAll('[data-key]')) g.classList.toggle('glow', g.dataset.key === k);
}

// ---- pages: start, work, end
let last = () => {};
function show(page) {
  for (const p of ['start', 'work', 'end', 'trial', 'ran', 'ours', 'written']) $(p).hidden = p !== page;
  document.body.dataset.page = page;
  document.querySelectorAll('.done').forEach(g => g.classList.remove('done'));
  $('picker').hidden = page !== 'start';
  glow(page === 'start' ? TRY[key] : '');
}
function progress(part, title = t('working'), note = t('hold')) {
  $('worktitle').textContent = title; $('worknote').textContent = note;
  $('bar').value = part; $('percent').textContent = Math.floor(part * 100) + ' %';
}
function trouble(kind) {
  last = () => trouble(kind);
  show('start');
  $('trouble').hidden = false;
  $('trouble').replaceChildren(el('strong', t('e_' + kind)), el('span', t('e_' + kind + '_t')));
  $('go').textContent = t('again');
}
function save(name, data, type) {
  const a = el('a'); a.href = URL.createObjectURL(new Blob([data], { type })); a.download = name; a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60000);
}
function result(p, saved, dump) {
  last = () => result(p, saved, dump);
  show('end');
  glow(p.boot_key);
  const good = !p.missing.length;
  document.body.dataset.good = good;
  $('verdict').textContent = t(good ? 'yes' : 'no');
  $('why').textContent = t(good ? 'yestext' : 'notext');
  $('missing').replaceChildren(...p.missing.map(m => el('li', t('m_' + m))));
  const two = p.panels.some(s => s.lines?.length), sizes = [...new Set(p.panels.filter(s => !two || !s.select).map(s => s.width + '×' + s.height))], second = two ? [...new Set(p.panels.filter(s => s.select).map(s => s.width + '×' + s.height))] : [], known = Object.values(p.keys);
  const extra = known.filter(k => k.startsWith('0x')).length;
  const rows = [[t('flash'), p.flash_bytes / (1 << 20) + ' ' + t('mb')], [t('screen'), !sizes.length ? t('nokey') : (sizes.length > 1 ? t('oneof') + ' ' : '') + sizes.join(', ')],
    ...(second.length ? [[t('t_panel2'), second.join(', ')]] : []),
    [t('keys'), `${known.length - extra} ${t('found')}` + (extra ? `, ${extra} ${t('extra')}` : '')], [t('boot'), p.boot_key ? label(p.boot_key) : t('nokey')]];
  $('facts').replaceChildren(...rows.flatMap(([a, b]) => [el('dt', a), el('dd', b)]));
  $('saved').hidden = $('ended').hidden = !saved;
  offer(p, dump);
  $('trying').hidden = !live;
  $('try').onclick = () => trial(p, dump);
  $('save').onclick = () => save('phone-profile.json', JSON.stringify({ ...p, pins: p.pins }, null, 1), 'application/json');
}

// ---- the firmware for us, only if the owner says so
let model = '', gave = false, typed = ''; // the same person may send the result of the trial after it
const offers = dump => !!RECEIVER && !!dump && !!firmware(dump, null);
function offer(p, dump) {
  const show_ = offers(dump), found = show_ ? imeis(dump, p.own) : [], say = k => { $('given').textContent = k && t(k); };
  $('giving').hidden = !show_;
  if (!show_) return;
  $('givepart').textContent = t(p.own ? 'givepart' : 'givepart_u');
  // in groups, as on a label; the slots behind the second are wiped too, but no label has them
  $('imeis').textContent = found.slice(0, 2).map(n => n.replace(/^(..)(.{6})(.{6})(.)$/, '$1 $2 $3 $4')).join('\n');
  $('imeiwhy').textContent = t(found.length ? 'imeiwhy' : 'imeiwhy_u');
  $('imeis').hidden = $('imeiask').hidden = !found.length; $('imeiother').hidden = !!found.length;
  $('imeiyes').checked = $('imeino').checked = false; $('imei').value = typed = '';
  $('imeiyes').onchange = $('imeino').onchange = () => { $('imeiother').hidden = !$('imeino').checked; say(''); };
  const number = () => $('imeiother').hidden ? '' : $('imei').value.replace(/\D/g, '');
  $('imei').oninput = () => { const n = number(); say(n.length < 15 ? '' : !isImei(n) ? 'imeibad' : knows(dump, n) ? '' : 'imeiaway'); };
  $('model').value = model; say(''); $('give').disabled = false; gave = false;
  $('giving').onsubmit = async e => {
    e.preventDefault();
    if (found.length && !$('imeiyes').checked && !$('imeino').checked) return say('imeiasked');
    typed = number();
    if (typed ? !isImei(typed) : found.length && $('imeino').checked) return say('imeibad');
    model = $('model').value; $('give').disabled = true; say('giving');
    try { await share(dump, p.own, model, { profile: p }, typed); gave = true; say('given'); } catch (x) { console.error(x); $('give').disabled = false; say('notgiven'); }
  };
}

const get = async f => { const r = await fetch(f); if (!r.ok) throw new Trouble('other', f); return new Uint8Array(await r.arrayBuffer()); };
const files = { reader: get('reader.bin'), wasm: get('profile.wasm'), writer: get('writer.bin') };
// one image for each size of the main screen; only the one that is needed is fetched
const system = p => get(`losos-${p.width}x${p.height}.bin`).catch(() => null);
// installing is offered only to who asks for it, until it was tried on real phones
const installs = new URLSearchParams(location.search).has('install');
Object.values(files).forEach(f => f.catch(() => {}));

let live = null; // the phone while it still listens
async function analyse(dump, saved) {
  progress(1, t('look'), '');
  result(await profile(await files.wasm, dump), saved, dump);
}
function told(e) {
  console.error(e);
  const kind = e instanceof Trouble ? e.kind : { NotFoundError: 'none', NetworkError: 'gone', SecurityError: 'busy', AbortError: 'gone' }[e.name];
  // not seen: perhaps the next key is the right one
  if (kind === 'none') { key = (key + 1) % TRY.length; keys(); }
  trouble({ noise: 'gone', refused: 'silent' }[kind] ?? (T.en['e_' + kind] ? kind : 'other'));
}

// ---- the trial: memory, screen, keys
async function trial(p, dump) {
  const phone = live, report = { profile: p, trial: {} };
  live = null;
  const state = { t_ram: 't_wait', t_panel: '', t_keys: '', t_sound: '' }, parts = [];
  let note = '', done = false, mainWorks = false, keep = false, main = null;
  const draw = () => {
    show('trial');
    $('states').replaceChildren(...Object.entries(state).flatMap(([k, v]) => [el('dt', t(k)), el('dd', (Array.isArray(v) ? v : [v]).map(t).join(' '))]));
    $('trialnote').textContent = t(note);
    $('trialtitle').textContent = t(done ? 'trialend' : 'trial');
    $('trialsave').hidden = $('trialagain').hidden = !done;
    $('running').hidden = !(done && keep);
    $('installing').hidden = !(done && keep && installs && report.trial.flash && !report.trial.flash.problem);
  };
  last = () => { draw(); marks(); };
  const seen = new Set();
  const marks = () => { for (const g of document.querySelectorAll('[data-key]')) g.classList.toggle('done', seen.has(g.dataset.key)); };
  const ask = names => new Promise(r => $('answers').replaceChildren(...names.map(n => { const b = el('button', t(n), 'plain'); b.type = 'button'; b.dataset.t = n; b.onclick = () => { $('answers').replaceChildren(); r(n); }; return b; })));
  $('answers').replaceChildren(); draw();
  try {
    const ram = report.trial.ram = await phone.trial();
    state.t_ram = ram.ok ? 't_ok' : ram.known ? 'ram_bad' : 'ram_new';
    state.t_panel = 't_wait'; draw();
    await phone.pins(p.pins);
    await phone.lines(p.lines);
    const places_ = [...new Map(p.panels.map(x => [x.select, x])).values()].sort((a, b) => a.select - b.select), two = places_.length > 1 && places_.every(x => x.lines?.length);
    if (two) { delete state.t_keys; delete state.t_sound; Object.assign(state, { t_panel2: '', t_keys: '', t_sound: '' }); }
    report.trial.panels = [];
    report.trial.analog = { before: await phone.analog() };
    // all are asked before one gets a command
    for (const x of places_) report.trial.panels.push({ select: x.select, answers: await phone.panel(x) });
    let any = false;
    for (const [i, found] of report.trial.panels.entries()) {
      const mine = recognise(p.panels, found.select, found.answers), row = two && i ? 't_panel2' : 't_panel';
      if (!mine) { if (two || !any && i === places_.length - 1) state[row] = 'panel_new'; continue; }
      any = true; state[row] = 't_wait'; draw();
      found.at = mine.at; await phone.show(mine, p.panels);
      note = two && i ? 'see2' : 'see'; draw();
      const seen = () => ask(['see_yes', 'see_odd', 'see_glow', 'see_no']);
      found.seen = await seen();
      report.trial.analog.after ??= await phone.analog();
      if (found.seen === 'see_no') {
        await phone.light(0); await phone.oldLight();
        note = 'seeagain'; draw();
        found.again = await seen();
      }
      // each size of the main screen has an image of its own, with one design in it
      if (found.select === 0) main = mine;
      if (found.select === 0) mainWorks = (found.again ?? found.seen) === 'see_yes';
      state[row] = { see_yes: ['t_ok', mine.width + '×' + mine.height], see_odd: 'odd', see_glow: 'glows', see_no: 'dark' }[found.again ?? found.seen];
      note = ''; draw();
      if (!two) break;
    }
    const places = Object.keys(p.keys).map(Number), hit = report.trial.keys = [];
    note = 'press';
    let over = false, count = 0;
    const wait = () => { note = 'press'; ask(['enough']).then(() => { over = true; }); };
    wait();
    const names = report.trial.names = {}; // what the owner calls the keys that have no name of their own
    let power = false;
    // the table may hold keys that this model does not have: so only what was pressed is counted
    const tell = () => { state.t_keys = ['pressed', String(hit.length + power)]; draw(); marks(); };
    tell();
    while (!over) {
      const k = await phone.keys(places);
      if (k.presses !== count) {
        count = k.presses;
        if (!hit.includes(k.place)) {
          hit.push(k.place); seen.add(p.keys[k.place]); tell();
          if (/^0x/.test(p.keys[k.place] ?? '0x')) {
            note = 'which'; draw(); marks();
            const n = names[k.place] = await ask(['volume_up', 'volume_down', 'camera', 'torch', 'lid', 'another']);
            seen.add(n); wait(); tell();
          }
        }
      }
      if (k.power && !power) { report.trial.power = power = true; seen.add('power'); tell(); }
      await new Promise(r => setTimeout(r, 25));
    }
    $('answers').replaceChildren();
    await sound(phone, report.trial, parts, ask, (s, n) => { state.t_sound = s; note = n; draw(); marks(); });
    await phone.light(0);
    // the writer is asked what it thinks of the flash chip and the line. It writes nothing for that
    if (p.own) try { report.trial.flash = await phone.writer(await files.writer, p.own[0], dump.length); } catch (e) { if (e.kind !== 'locked') throw e; report.trial.flash = { problem: e.message }; }
    const image = ram.ok && mainWorks && await system(main);
    keep = !!image;
    if (keep) live = phone;
    $('run').onclick = () => start(phone, dump, image, parts);
    $('install').onclick = async () => {
      live = null;
      try { const [line] = p.own, mine = await ready(await files.wasm, dump, image, parts); await put(phone, line, installed(dump, mine, line), dump, 'installed'); } catch (e) { told(e); await phone.close(); }
    };
    note = 'trialsave'; done = true; draw(); marks();
    $('trialsave').onclick = () => save('phone-check.json', JSON.stringify(report, null, 1), 'application/json');
    // who has sent the firmware may send this with one press
    if (gave) ask(['giveresult']).then(async () => {
      note = 'giving'; draw(); marks();
      try { await share(dump, p.own, model, report, typed); note = 'given'; } catch (x) { console.error(x); note = 'notgiven'; }
      draw(); marks();
    });
  } catch (e) { keep = false; live = null; told(e); } finally { if (!keep) await phone.close(); }
}
// From the quietest up, each step only when it is asked for; then the chip's other amplifier, from the quietest again.
const LEVELS = [60, 120, 250, 500, 1000];
async function sound(phone, report, parts, ask, tell) {
  tell('t_wait', '');
  const jack = await phone.jack(), told = report.sound = { jack, tries: [] };
  let heard = null;
  tries: for (const amplifier of [1, 0]) {
    await phone.speaker(amplifier);
    for (let i = 0; i < LEVELS.length;) {
      await phone.beeps(LEVELS[i]);
      tell('t_wait', 'hearing');
      const a = await ask(['hear_yes', 'hear_louder', 'hear_again', 'hear_no']);
      tell('t_wait', '');
      if (a === 'hear_again') continue;
      told.tries.push([amplifier, LEVELS[i], a]);
      if (a === 'hear_yes') { heard = amplifier; await phone.sound(LEVELS[i]); told.microphone = await phone.hear(); break tries; }
      if (a === 'hear_no') break tries;
      i++;
    }
  }
  await phone.soundOff();
  if (heard !== null) { parts.push('sound'); if (!jack.plugged) parts.push('jack'); if (!heard) parts.push('amplifierA'); }
  tell(heard !== null ? 't_ok' : told.tries.at(-1)[2] === 'hear_no' ? 'skipped' : 'silent', '');
}
/** `what`: the flash as it shall be and the order of its sectors. `now`: how it was read; it must still be so, or nothing is written. */
async function put(phone, line, what, now, done) {
  let begun = false;
  const leave = e => { e.preventDefault(); };
  last = () => {};
  addEventListener('beforeunload', leave);
  try {
    show('work'); progress(0, t('checking'), t('writenote'));
    await phone.writer(await files.writer, line, now.length);
    if (!await phone.holds(now)) throw new Trouble('moved');
    await phone.rehearse(now, line);
    begun = true;
    await phone.write(what.image, line, what.order, x => progress(x * 0.98, t('writing'), t('writenote')));
    progress(0.99, t('proving'), t('writenote'));
    // all of it, the phone's own part too
    if (!await phone.holds(what.image.length === now.length ? join(what.image, now, line) : what.image)) throw new Trouble('worn', 'sum');
    last = () => { show('written'); $('writtentitle').textContent = t(done); $('writtentext').textContent = t(done + 'text'); };
    last();
  } catch (e) { console.error(e); if (begun && e.kind !== 'worn' && e.kind !== 'locked') trouble('half'); else told(e); } finally { removeEventListener('beforeunload', leave); await phone.close(); }
}
const join = (image, own, line) => { const d = image.slice(); d.set(own.subarray(line), line); return d; };

// ---- a phone that has our system, or half of it
function known(now) {
  const phone = live;
  $('returning').hidden = true; $('oldnote').textContent = '';
  last = () => show('ours'); last();
  $('old').onchange = async e => {
    const [f] = e.target.files; e.target.value = '';
    if (!f) return;
    const say = k => { $('oldnote').textContent = t(k); $('returning').hidden = k !== 'old_ok' || !phone; };
    try {
      const d = new Uint8Array(await f.arrayBuffer()), backup = d.length === 2 * now.length && d.subarray(0, now.length).every((b, i) => b === d[now.length + i]) ? d.slice(0, now.length) : d;
      const { own } = ours(backup) ? {} : await profile(await files.wasm, backup);
      if (!own) return say('old_bad');
      if (!same(backup, now, own[1])) return say('old_other');
      say('old_ok');
      $('restore').onclick = async () => {
        live = null;
        try { show('work'); progress(0, t('checking'), t('writenote')); const ram = await phone.trial(); if (!ram.ok) throw new Trouble('other', 'ram'); await put(phone, own[0], restored(backup, own[0]), now, 'back'); } catch (x) { told(x); await phone.close(); }
      };
    } catch (x) { console.error(x); say('old_bad'); }
  };
}
$('oursagain').onclick = $('writtenagain').onclick = () => $('back').click();
async function start(phone, dump, system, parts) {
  live = null;
  last = () => {};
  try {
    show('work'); progress(0, t('sending'), t('runwhy'));
    await phone.run(await ready(await files.wasm, dump, system, parts), x => progress(x, t('sending'), t('runwhy')));
    show('ran');
  } catch (e) { told(e); } finally { await phone.close(); }
}
$('ranagain').onclick = () => $('back').click();
$('trialagain').onclick = () => $('back').click();

$('go').onclick = async () => {
  if (!navigator.usb) return trouble('browser');
  await live?.close(); live = null;
  let phone;
  const leave = e => { e.preventDefault(); };
  try {
    const reader = await files.reader;
    phone = new Phone(await navigator.usb.requestDevice({ filters: [IDS] }));
    show('work'); progress(0, t('hello'));
    addEventListener('beforeunload', leave);
    try { await phone.open(); } catch (e) { throw e.name === 'NetworkError' || e.name === 'SecurityError' ? new Trouble('busy', e.message) : e; }
    await phone.start(reader);
    const dump = await phone.read(await phone.size(), p => progress(p));
    if (installs && ours(dump)) { live = phone; return known(dump); }
    save(`phone-${ours(dump) ? 'with-losos' : 'backup'}-${new Date().toLocaleDateString('sv')}.bin`, dump, 'application/octet-stream');
    live = phone;
    await analyse(dump, true);
  } catch (e) { live = null; await phone?.close(); told(e); } finally { removeEventListener('beforeunload', leave); }
};
$('file').onchange = async e => {
  const [f] = e.target.files; e.target.value = '';
  if (!f) return;
  try { show('work'); progress(0, t('look'), ''); await analyse(new Uint8Array(await f.arrayBuffer()), false); } catch (x) { told(x); }
};
$('back').onclick = async () => { await live?.close(); live = null; last = () => {}; $('trouble').hidden = true; words(); show('start'); };

function words() {
  document.documentElement.lang = lang;
  for (const e of document.querySelectorAll('[data-t]')) e.textContent = t(e.dataset.t);
  document.title = t('title');
  $('lang').value = lang;
  keys();
}
$('lang').onchange = () => { lang = $('lang').value; try { localStorage.setItem('losos-lang', lang); } catch { /* then not */ } words(); last(); };
words();
show('start');
if (!navigator.usb) trouble('browser');
