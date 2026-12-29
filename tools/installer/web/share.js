// Gives the firmware of a phone to the developers, if its owner wants that. What is the owner's is cut off here, before anything is sent.
import { ours } from './phone.js';
/** Where it goes; empty = the page does not offer it. The Content-Security-Policy in index.html has to name it too. */
export const RECEIVER = 'https://losos-firmware.losos.workers.dev';
const MIB = 1 << 20;

/** The records at the line: number and place of each. */
function records(d, at) {
  const half = o => d[o] | d[o + 1] << 8, all = [];
  for (let o = at + 4; o + 4 <= d.length;) {
    const id = half(o), n = half(o + 2);
    if (id === 0xffff || !n) break;
    o += 4 + (n + 3 & ~3);
    all.push({ id, bytes: d.subarray(o - (n + 3 & ~3), o - (n + 3 & ~3) + n), end: o });
  }
  return all;
}
/** 15 digits whose last one fits the others, as every IMEI has it. */
export const isImei = t => /^\d{15}$/.test(t) && [...t].reverse().reduce((a, c, i) => a + (i % 2 ? c * 2 - (c > 4 ? 9 : 0) : +c), 0) % 10 === 0;
const SLOTS = [5, 377, 390, 484], ADDRESS = 401; // the records with the IMEI of each SIM slot; that of the Bluetooth address
/** The IMEIs in the records, the one of the first SIM first. They are shown to the owner only, to be compared and wiped. */
export function imeis(dump, own) {
  if (!own) return [];
  const all = records(dump, own[1]);
  // two digits a byte, the lower half first; the very first half byte says what kind of number it is
  const read = b => [...b.subarray(0, 8)].map(x => (x & 15).toString(16) + (x >> 4).toString(16)).join('').slice(1);
  return [...new Set(SLOTS.flatMap(s => all.filter(r => r.id === s && r.bytes.length >= 8).map(r => read(r.bytes))))].filter(isImei);
}
/** The ways a number may be written: digits swapped in bytes with a half byte before or behind them, in order, as text, as 16-bit text. */
function ways(t) {
  const swap = h => h.match(/../g).map(x => parseInt(x[1] + x[0], 16)), plain = h => h.match(/../g).map(x => parseInt(x, 16)), text = [...t].map(c => c.charCodeAt(0));
  // seven whole bytes in the middle are enough to know it by; the odd half is taken with them
  return [{ find: swap(t.slice(1)), before: 1 }, { find: swap(t.slice(0, 14)), after: 1 }, { find: plain(t.slice(1)), before: 1 }, { find: plain(t.slice(0, 14)), after: 1 }, { find: text }, { find: text.flatMap(c => [c, 0]) }, { find: [...t].map(Number) }];
}
/** Wipe these bytes wherever they are. Returns how often they were there. */
function wipe(d, { find, before = 0, after = 0 }) {
  let n = 0;
  for (let i = d.indexOf(find[0]); i >= 0; i = d.indexOf(find[0], i + 1)) if (find.every((b, k) => d[i + k] === b)) { d.fill(0, Math.max(0, i - before), i + find.length + after); n++; }
  return n;
}
/** `typed`: an IMEI that the owner knows and the records do not have. */
function nameless(d, dump, own, typed) {
  for (const t of [...imeis(dump, own), typed].filter(isImei)) ways(t).forEach(w => wipe(d, w));
  for (const r of own ? records(dump, own[1]) : []) if (r.id === ADDRESS && new Set(r.bytes).size > 3) wipe(d, { find: [...r.bytes.subarray(0, 6)] });
  return d;
}
/** Whether that number stands anywhere in the phone in a way we know: only then can it be said to be wiped. */
export const knows = (dump, t) => isImei(t) && ways(t).some(w => wipe(dump.slice(), w) > 0);

/** The settings of the maker alone, nameless: radio calibration. Not the files behind them, where contacts and messages are. */
export function calibration(dump, own, typed) {
  const all = own && !ours(dump) ? records(dump, own[1]) : [], end = all.at(-1)?.end;
  return all.length >= 40 && [1, 2, 5].every(i => all.some(r => r.id === i)) && end - own[1] <= 0x8000 ? nameless(dump.slice(own[1], end), dump, own, typed) : null;
}
/**
 * The vendor's software alone. `own` is that of the profile: from its first number on the flash is the phone's own. If that place was not found,
 * the last quarter goes, which on the phones looked at has more than all of it. Null: there is nothing to give, as with our system in it, whose
 * contacts lie before the line.
 */
export function firmware(dump, own, typed) {
  if (ours(dump) || dump.length < 2 * MIB) return null;
  return nameless(dump.slice(0, own ? own[0] : dump.length - dump.length / 4), dump, own, typed);
}

const hex = b => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('');
async function send(way, path, body, type) {
  const r = await fetch(RECEIVER + path, { method: way, body, headers: { 'content-type': type }, credentials: 'omit', referrerPolicy: 'no-referrer' });
  if (!r.ok) throw Error(`${path.split('/')[1]}: ${r.status} ${await r.text()}`);
}
/** `report`: the profile or the result of the trial. `model`: what the owner calls the phone. `typed`: see `nameless`. */
export async function share(dump, own, model, report, typed = '') {
  const d = firmware(dump, own, typed), c = calibration(dump, own, typed), sum = hex(await crypto.subtle.digest('SHA-256', d));
  await send('PUT', `/firmware/${sum}`, d, 'application/octet-stream');
  if (c) await send('PUT', `/calibration/${sum}`, c, 'application/octet-stream');
  await send('POST', `/report/${sum}`, JSON.stringify({ model: model.trim().slice(0, 80), whole: !!own, ...report }), 'application/json');
}
