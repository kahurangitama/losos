// Gives the firmware of a phone to the developers, if its owner wants that. What is the owner's is cut off here, before anything is sent.
import { ours } from './phone.js';
/** Where it goes; empty = the page does not offer it. The Content-Security-Policy in index.html has to name it too. */
export const RECEIVER = '';
const MIB = 1 << 20;

/** The records at the line: number and place of each. */
function records(d, at) {
  const half = o => d[o] | d[o + 1] << 8, all = [];
  for (let o = at + 4; o + 4 <= d.length;) {
    const id = half(o), n = half(o + 2);
    if (id === 0xffff || !n) break;
    all.push({ id, bytes: d.subarray(o + 4, o + 4 + n) });
    o += 4 + (n + 3 & ~3);
  }
  return all;
}
/**
 * The vendor's software alone. `own` is that of the profile: from its first number on the flash is the phone's own. If that place was not found,
 * the last quarter goes, which on the phones looked at has more than all of it. Null: there is nothing to give, as with our system in it, whose
 * contacts lie before the line.
 */
export function firmware(dump, own) {
  if (ours(dump) || dump.length < 2 * MIB) return null;
  const d = dump.slice(0, own ? own[0] : dump.length - dump.length / 4);
  // the numbers of the phone, should they stand somewhere else too
  for (const { id, bytes } of own ? records(dump, own[1]) : []) {
    if (![5, 377, 390, 484].includes(id)) continue;
    const imei = bytes.subarray(0, 8);
    if (imei.length < 8 || new Set(imei).size < 4) continue;
    for (let i = d.indexOf(imei[0]); i >= 0 && i + 8 <= d.length; i = d.indexOf(imei[0], i + 1)) if (imei.every((b, k) => d[i + k] === b)) d.fill(0, i, i + 8);
  }
  return d;
}

const hex = b => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('');
async function send(way, path, body, type) {
  const r = await fetch(RECEIVER + path, { method: way, body, headers: { 'content-type': type }, credentials: 'omit', referrerPolicy: 'no-referrer' });
  if (!r.ok) throw Error(`${path.split('/')[1]}: ${r.status} ${await r.text()}`);
}
/** `report`: the profile or the result of the trial. `model`: what the owner calls the phone. */
export async function share(dump, own, model, report) {
  const d = firmware(dump, own), sum = hex(await crypto.subtle.digest('SHA-256', d));
  await send('PUT', `/firmware/${sum}`, d, 'application/octet-stream');
  await send('POST', `/report/${sum}`, JSON.stringify({ model: model.trim().slice(0, 80), whole: !!own, ...report }), 'application/json');
}
