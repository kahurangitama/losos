// The language, and the phone whose keys work. The texts of index.html are English; each other language is a file, loaded when asked for.
const TEXTS = {};

const $ = id => document.getElementById(id), all = q => document.querySelectorAll(q);
const LANGS = [...$('lang').options].map(o => o.value), english = {};
for (const e of all('[data-t]')) english[e.dataset.t] ??= e.textContent;
Object.assign(english, { title: document.title, closed: 'This app is not in the picture. Try 1, 2, 3 or #.', ends: 'No further from here. The red key leads home.' });
const known = l => LANGS.includes(l) && l;
let kept; try { kept = localStorage.getItem('losos-lang'); } catch { /* not allowed */ }
let lang = known(new URLSearchParams(location.search).get('lang')) || known(kept) || (navigator.languages ?? []).map(l => l.slice(0, 2)).find(known) || 'en';
const t = k => TEXTS[lang]?.[k] ?? english[k];

// ---- the phone: what the keys of LOSOS do on these pages of it
const PAGES = {
  home: { soft_left: 'menu', ok: 'menu', soft_right: 'contacts', up: 'control', left: 'widgets', call: 'dial' },
  menu: { ok: 'contacts', 1: 'talks', 2: 'contacts', 3: 'jall', '#': 'settings' },
  talks: { ok: 'conv' }, conv: {}, contacts: { ok: 'contacts_card' }, contacts_card: {}, jall: { ok: 'talk', call: 'talk' }, talk: {},
  settings: { ok: 'display' }, display: { ok: 'hues' }, hues: {}, control: {}, widgets: { right: 'home', soft_right: 'contacts' }, dial: {},
};
let page = 'home', way = [];
const shots = () => lang === 'uk' ? 'uk' : 'en';
function show(to, hint = 'hint') {
  page = to;
  $('screen').setAttribute('href', `img/${shots()}/${to}.png`);
  for (const k of all('.key')) k.classList.toggle('leads', !!where(k.dataset.key));
  $('hint').textContent = t(hint);
}
/** Where a key leads from here; the right soft key goes back, the red one home. */
function where(k) {
  if (PAGES[page][k]) return PAGES[page][k];
  if (page !== 'home' && (k === 'end' || k === 'soft_right')) return k === 'end' ? 'home' : way.at(-1) ?? 'home';
}
function press(k) {
  const to = where(k);
  if (!to) return show(page, page === 'menu' && /^[\d*]$/.test(k) ? 'closed' : page === 'home' ? 'hint' : 'ends');
  if (to === 'home') way = []; else if (k === 'soft_right' && !PAGES[page][k]) way.pop(); else way.push(page);
  show(to);
}
for (const k of all('.key')) {
  k.addEventListener('click', () => press(k.dataset.key));
  k.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); press(k.dataset.key); } });
}
for (const p of Object.keys(PAGES)) $('screen').addEventListener('load', () => { new Image().src = `img/${shots()}/${p}.png`; }, { once: true });

async function speak() {
  // the checking page speaks the same language
  for (const e of all('a[href^="install/"]')) e.href = `install/?lang=${lang}`;
  const asked = lang;
  for (const again of ['', '?again']) if (lang !== 'en' && !TEXTS[asked]) try { TEXTS[asked] = (await import(`./lang-${asked}.js${again}`)).default; } catch { /* the network: once more, then English */ }
  if (asked !== lang) return; // another one was chosen meanwhile
  document.documentElement.dir = lang === 'ur' ? 'rtl' : 'ltr';
  document.documentElement.lang = lang;
  document.title = t('title');
  $('lang').value = lang;
  for (const e of all('[data-t]')) e.textContent = t(e.dataset.t);
  for (const e of all('[data-shot]')) e.src = `img/${shots()}/${e.dataset.shot}.png`;
  $('mend').href = 'https://github.com/kahurangitama/losos/' + (lang === 'en' ? 'tree/main/site' : `blob/main/site/lang-${lang}.js`);
  show(page);
}
$('lang').onchange = () => {
  lang = $('lang').value;
  try { localStorage.setItem('losos-lang', lang); } catch { /* then not */ }
  speak();
};
speak();
