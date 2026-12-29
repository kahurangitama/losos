// What leaves the page, and what the receiver takes. `node --test tools/installer/test/share.test.mjs`; with STOCK_FLASH, SIGMA_FLASH real dumps too.
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { firmware } from '../web/share.js';
import worker, { LIMITS } from '../receiver/worker.js';

const LINE = 0x3a8000, IMEI = [0x3a, 0x15, 0x62, 0x37, 0x48, 0x59, 0x60, 0x71];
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
for (const [name, path, line, records] of [['E281', process.env.STOCK_FLASH, 0x3a8000, 0x3b0000], ['Sigma', process.env.SIGMA_FLASH, 0x3c0000, 0x3c0000]]) test(`a real phone: ${name}`, { skip: !path }, () => {
  const d = new Uint8Array(readFileSync(path)), f = firmware(d, [line, records]);
  assert.equal(f.length, line);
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
  for (let i = 0; i < LIMITS.all; i++) b.all.set(`firmware/${i}`, '');
  assert.equal(await status('PUT', `/firmware/${s}`, f), 507);
});
