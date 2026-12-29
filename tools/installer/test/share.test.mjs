// What leaves the page, and what the receiver takes. `node --test tools/installer/test/share.test.mjs`; with STOCK_FLASH, SIGMA_FLASH real dumps too.
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { calibration, firmware, imeis, isImei, knows } from '../web/share.js';
import worker, { LIMITS } from '../receiver/worker.js';

const LINE = 0x3a8000, NUMBER = '490154203237518', IMEI = [0x4a, 0x09, 0x51, 0x24, 0x30, 0x32, 0x57, 0x81]; // the example number of the standard
/** A made-up phone: noise, the word of the boot ROM, records with an IMEI behind the line, and the same IMEI once before it. */
function phone() {
  let n = 9; const d = new Uint8Array(4 << 20).map(() => (n = Math.imul(n, 1664525) + 1013904223 >>> 0) >>> 24), v = new DataView(d.buffer);
  v.setUint32(0x20, 0x36353632, true);
  let o = LINE + 4;
  for (const [id, data] of [[1, [1, 2, 3, 4]], [5, IMEI], [2, [9]]]) { v.setUint16(o, id, true); v.setUint16(o + 2, data.length, true); d.set(data, o + 4); o += 4 + (data.length + 3 & ~3); }
  v.setUint16(o, 0xffff, true);
  d.set(IMEI, 0x2345);
  return d;
}
const has = (d, x) => Buffer.from(d.buffer, d.byteOffset, d.length).includes(Buffer.from(x));
test('nothing of the owner is in what is sent', () => {
  const d = phone(), f = firmware(d, [LINE, LINE]);
  assert.equal(f.length, LINE);
  assert.ok(has(d, IMEI) && !has(f, IMEI), 'the IMEI is gone wherever it stood');
  assert.ok(f.every((b, i) => b === d[i] || i >= 0x2345 && i < 0x234d), 'all else is as it was');
  assert.equal(firmware(d, null).length, 3 << 20, 'without a line the last quarter goes');
  d.set(new TextEncoder().encode('LOSOS'), 0x24);
  assert.equal(firmware(d, [LINE, LINE]), null, 'our own system has the contacts elsewhere');
});
test('the IMEI is found, shown and wiped in every way it is written; the files behind the records never go', () => {
  const d = phone(), v = new DataView(d.buffer), text = t => new TextEncoder().encode(t), secret = text('Mum 0501112233');
  let o = LINE + 4;
  for (let id = 1; id <= 45; id++) { const data = id === 5 ? IMEI : [id, 1, 2, 3]; v.setUint16(o, id, true); v.setUint16(o + 2, data.length, true); d.set(data, o + 4); o += 4 + data.length; }
  v.setUint16(o, 0xffff, true); d.set(secret, LINE + 0x7f00); d.set(secret, LINE + 0x9000); d.set(text(NUMBER), 0x9001); d.set([0x49, 0x01, 0x54, 0x20, 0x32, 0x37, 0x51, 0x8f], 0xa003);
  const before = d.slice(), own = [LINE, LINE], c = calibration(d, own), f = firmware(d, own);
  assert.deepEqual(imeis(d, own), [NUMBER]);
  assert.equal(c.length, o - LINE);
  for (const x of [c, f]) for (const w of [IMEI, IMEI.slice(1), text(NUMBER), [0x01, 0x54, 0x20, 0x32, 0x37, 0x51]]) assert.ok(!has(x, w));
  assert.ok(!has(c, secret) && f.length === LINE);
  assert.ok(c.filter((b, i) => b !== d[LINE + i]).length === 8, 'nothing else of the calibration is touched');
  assert.deepEqual(d, before, 'the copy of the owner stays whole');
  assert.equal(calibration(d, null), null); assert.equal(calibration(phone(), own), null, 'no real set of records');
});
test('a number that the owner types is looked for too', () => {
  const d = phone(), other = '356938035643809', swapped = [0x53, 0x96, 0x83, 0x30, 0x65, 0x34, 0x08];
  assert.ok(isImei(other) && !isImei('356938035643808') && !isImei('12'));
  assert.ok(!knows(d, other));
  d.set(swapped, 0x7777); d[0x777e] = 0xf9;
  assert.ok(knows(d, other) && has(firmware(d, [LINE, LINE]), swapped) && !has(firmware(d, [LINE, LINE], other), swapped));
  assert.ok(!has(firmware(d, null, other), swapped), 'without a line as well');
});
for (const [name, path, line, records] of [['E281', process.env.STOCK_FLASH, 0x3a8000, 0x3b0000], ['Sigma', process.env.SIGMA_FLASH, 0x3c0000, 0x3c0000]]) test(`a real phone: ${name}`, { skip: !path }, () => {
  const d = new Uint8Array(readFileSync(path)), f = firmware(d, [line, records]);
  assert.equal(f.length, line);
  const c = calibration(d, [line, records]);
  assert.ok(c && c.length < 0x7000);
  const wiped = c.reduce((n, b, i) => n + (b !== d[records + i]), 0), found = imeis(d, [line, records]);
  assert.ok(found.length >= 1 && found.every(isImei) && wiped > 20 && wiped < 64, String(wiped));
  assert.ok(found.every(n => !knows(c, n) && !knows(f, n)), 'none is left');
  let changed = 0; for (let i = 0; i < f.length; i++) if (f[i] !== d[i]) changed++;
  console.log(name, 'bytes blanked before the line:', changed);
});

const sum = d => createHash('sha256').update(d).digest('hex');
function bucket() {
  const all = new Map();
  return { all, head: async k => all.has(k) ? {} : null, list: async ({ prefix, limit }) => ({ objects: [...all.keys()].filter(k => k.startsWith(prefix)).slice(0, limit) }),
    put: async (k, d, o) => { if (o?.sha256 && sum(Buffer.from(d)) !== o.sha256) throw Error('sum'); all.set(k, d); } };
}
const PAGE = 'https://kahurangitama.github.io';
const ask = (b, method, path, body, origin = PAGE) => worker.fetch(new Request('https://x' + path, { method, body, headers: { origin, ...(body && { 'content-length': String(body.length) }) } }), { FIRMWARE: b });
test('the receiver takes firmware and its reports, and gives nothing back', async () => {
  const b = bucket(), f = firmware(phone(), [LINE, LINE]), s = sum(f), status = async (...a) => (await ask(b, ...a)).status;
  assert.equal(await status('POST', `/report/${s}`, '{}'), 409);
  assert.equal(await status('PUT', `/firmware/${s}`, f), 201);
  assert.equal(await status('PUT', `/firmware/${s}`, f), 200, 'only once');
  assert.equal(await status('POST', `/report/${s}`, '{"model":"X"}'), 201);
  assert.equal(await status('POST', `/report/${s}`, '{"trial":{}}'), 201);
  assert.deepEqual([...b.all.keys()].filter(k => !k.startsWith('days/')), [`firmware/${s}.bin`, `reports/${s}-profile.json`, `reports/${s}-trial.json`]);
  for (const way of ['GET', 'DELETE']) assert.equal(await status(way, `/firmware/${s}`), 405);
  assert.equal(await status('PUT', `/calibration/${s}`, new Uint8Array(27000)), 201);
  assert.equal(await status('PUT', `/calibration/${s}`, new Uint8Array(40000)), 413);
  assert.equal(await status('PUT', `/calibration/${'1'.repeat(64)}`, new Uint8Array(27000)), 409);
  assert.equal(await status('GET', `/calibration/${s}`), 405);
  const r = await ask(b, 'OPTIONS', `/firmware/${s}`); assert.deepEqual([r.status, r.headers.get('access-control-allow-origin')], [204, PAGE]);
});
test('the receiver refuses the rest', async () => {
  const b = bucket(), f = firmware(phone(), [LINE, LINE]), s = sum(f), whole = phone(), status = async (...a) => (await ask(b, ...a)).status;
  assert.equal(await status('PUT', `/firmware/${s}`, f, 'https://evil.example'), 403);
  assert.equal(await status('PUT', `/firmware/${'0'.repeat(64)}`, f), 400, 'another sum');
  assert.equal(await status('PUT', `/firmware/${sum(whole)}`, whole), 400, 'a whole flash holds personal data');
  assert.equal(await status('PUT', `/firmware/${s}`, new Uint8Array(5 << 20)), 413);
  const other = f.slice(); other[0x20] = 0; assert.equal(await status('PUT', `/firmware/${sum(other)}`, other), 400);
  assert.equal(await status('PUT', '/firmware/../x', f), 404);
  assert.equal(b.all.size, 0);
  for (let i = 0; i < LIMITS.day; i++) b.all.set(`days/${new Date().toISOString().slice(0, 10)}/${i}`, '');
  assert.equal(await status('PUT', `/firmware/${s}`, f), 429);
  b.all.clear(); for (let i = 0; i < LIMITS.all; i++) b.all.set(`firmware/${i}`, '');
  assert.equal(await status('PUT', `/firmware/${s}`, f), 507);
});
