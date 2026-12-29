// The phone's side is played here: the boot ROM's protocol and the reader's. `node --test tools/installer/test`, after build.sh.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { Phone, Trouble, frame, unframe, sum, profile, ready, recognise, installed, restored, ours, same } from '../web/phone.js';

const built = f => readFileSync(new URL(`../../../${process.env.BUILT ?? 'build/installer'}/${f}`, import.meta.url));
const reader = new Uint8Array(built('reader.bin'));
const wasm = built('profile.wasm');

/** `spoil`: what this phone does wrong. */
export function played(flash, spoil = {}) {
  let rom = true, got = [], out = [], size = 0;
  const ends = [{ type: 'bulk', direction: 'in', endpointNumber: 3 }, { type: 'bulk', direction: 'out', endpointNumber: 2 }];
  const say = (code, data = []) => out.push(frame([code >> 8, code & 255, data.length >> 8, data.length & 255, ...data]));
  let reads = 0;
  return {
    log: [], configuration: null,
    async open() {}, async close() {}, async claimInterface() {},
    async selectConfiguration() { this.configuration = { interfaces: [{ alternate: { endpoints: ends } }] }; },
    async transferOut(_, d) {
      const bytes = new Uint8Array(d);
      if (rom) {
        if (spoil.deaf) throw Object.assign(new Error('gone'), { name: 'NetworkError' });
        const sync = Buffer.from(bytes).equals(Buffer.from(frame([0, 0x7e]))), body = sync ? {} : unframe(bytes);
        this.log.push(sync ? 'sync' : body.code);
        if (sync) say(0x81, [...Buffer.from('SPRD3\0')]);
        else {
          if (body.code === 1) size = new DataView(body.data.buffer).getUint32(4);
          if (body.code === 2) got.push(...body.data);
          if (body.code === 3) assert.deepEqual(new Uint8Array(got), reader.slice(0, size));
          say(0x80);
          if (body.code === 4) rom = false;
        }
      } else {
        const [magic, what, at, n] = new Uint32Array(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + 16));
        if (what === 33) { // a part of an image
          const part = bytes.slice(16);
          assert.equal(part.length, n);
          const bad = spoil.part && !this.spoiled && (this.spoiled = true);
          if (!bad) { this.image ??= []; this.image[at / 4096] = part; }
          out.push(new Uint8Array(new Uint32Array([bad ? 7 : sum(new Uint32Array(part.buffer)).sum, what, at, n]).buffer));
          return { status: 'ok', bytesWritten: bytes.length };
        }
        assert.equal(magic, 0x3144524c);
        if (what >= 48) { // the writer: `flash` is changed
          assert.ok(this.image?.length === 4, 'the writer was not sent');
          const answer = (told, ...a) => { out.push(new Uint8Array(new Uint32Array([told, what, at, n, ...a]).buffer)); return { status: 'ok', bytesWritten: bytes.length }; };
          if (what === 48) { this.line = at; return answer(0, spoil.locked ? 3 : 0, 0xc84016, 0, 3900); }
          if (what === 51) return answer(0, sum(new Uint32Array(flash.slice(at, at + n).buffer)).sum);
          assert.ok(what === 50 && at < this.line && at % 4096 === 0, 'written behind the line');
          const part = bytes.slice(16);
          (this.written ??= []).push(at);
          if (spoil.cut === this.written.length) { flash.fill(255, at, at + 4096); flash.set(part.subarray(0, 1000), at); throw Object.assign(Error('gone'), { name: 'NetworkError' }); }
          if (spoil.worn !== at) flash.set(part, at);
          if (spoil.slip && !this.slipped) { this.slipped = true; flash[at + 9] ^= 1; return answer(1, 0, 1); }
          return answer(sum(new Uint32Array(part.buffer)).sum, 0, 1);
        }
        if (what >= 16) { // the trial
          this.log.push([what, at, n]);
          if (what === 23 && !n) this.low = at;
          const { ram = [1, 0x605, 0, 0], ids = [0, 0, 0x9106], presses = [] } = spoil;
          const a = what === 16 ? ram : what === 25 ? [1, 900, 850, 700, 0, 0, 0, 0] : what === 26 ? spoil.jack ?? [0, 0, 2650] : what === 24 ? [5] : what === 18 ? (at || this.low === 22 ? ids : this.low === 28 ? [0x9307, 0, 0] : [0, 0, 0]) : what === 22 ? [(presses[Math.min(this.at = (this.at ?? -1) + 1, presses.length - 1)] ?? -1) + 1, Math.min(this.at + 1, presses.length), presses.length && this.at > presses.length ? 1 : 0] : [];
          out.push(new Uint8Array(new Uint32Array([0, what, at, n, ...a]).buffer));
          return { status: 'ok', bytesWritten: bytes.length };
        }
        let data = new Uint32Array(what === 0 ? [0x36320000, spoil.chip ?? 0x53433635, 1] : 0), told = 0;
        if (what) {
          const from = at - 0x10000000;
          assert.ok(from >= 0 && from + n <= 16 << 20);
          const part = new Uint8Array(n).map((_, i) => flash[(from + i) % flash.length]);
          if (spoil.unsteady && what === 2 && from) part[7] ^= 1;
          const w = new Uint32Array(part.buffer);
          told = sum(w).sum;
          if (what === 1) data = w;
          if (spoil.noise && what === 1 && ++reads === 40) { data = w.slice(); data[3] ^= 1; }
        }
        const all = new Uint8Array(16 + data.length * 4);
        all.set(new Uint8Array(new Uint32Array([told, what, at, n]).buffer));
        all.set(new Uint8Array(data.buffer, data.byteOffset, data.byteLength), 16);
        // it comes in pieces
        for (let i = 0; i < all.length; i += 1500) out.push(all.slice(i, i + 1500));
      }
      return { status: 'ok', bytesWritten: bytes.length };
    },
    async transferIn() { const d = out.shift(); return { status: 'ok', data: new DataView(d.buffer, d.byteOffset, d.byteLength) }; },
  };
}
const flash = (() => { let n = 5; return new Uint8Array(2 << 20).map(() => (n = Math.imul(n, 1664525) + 1013904223 >>> 0) >>> 24); })();
const met = async spoil => { const p = new Phone(played(flash, spoil)); await p.open(); await p.start(reader); return p; };
const fails = kind => e => e instanceof Trouble && e.kind === kind;

test('frames are those of the boot ROM', () => {
  // made with UniFlash, which phones have answered
  const hex = d => Buffer.from(frame(d)).toString('hex');
  assert.equal(hex([0, 0x7e]), '7e007d5e9f597e');
  assert.equal(hex([0, 0, 0, 0]), '7e0000000000007e');
  assert.equal(hex([0, 4, 0, 4, 0x40, 0, 0x40, 0]), '7e00040004400040002b907e');
  const d = [0, 2, 0, 3, 0x7e, 0x7d, 5];
  assert.deepEqual([...unframe(frame(d)).data], [0x7e, 0x7d, 5]);
  const bad = frame(d); bad[2] ^= 1;
  assert.throws(() => unframe(bad), fails('noise'));
});
test('a whole phone is copied, and its size found', async () => {
  const p = await met(), size = await p.size(), heard = [];
  assert.equal(size, flash.length);
  assert.ok(Buffer.from(await p.read(size, x => heard.push(x))).equals(Buffer.from(flash)));
  assert.ok(heard.every((x, i) => !i || x >= heard[i - 1]) && heard.at(-1) === 1);
});
test('a bad copy is never given', async () => {
  await assert.rejects(met({ chip: 1 }), fails('chip'));
  await assert.rejects(met({ deaf: true }), e => e.name === 'NetworkError');
  await assert.rejects((await met({ unsteady: true })).read(flash.length), fails('unsteady'));
  await assert.rejects((await met({ noise: true })).read(flash.length), fails('noise'));
});
test('the trial tells what it saw, and sends commands only to a panel it knows', async () => {
  const p = await met(), panels = [{ name: null, select: 0, init: [[0xfe], [0xc3, 1], [0xc9, 1]], width: 240, height: 320 }, { name: 'GC9106', select: 1, init: [{ wait: 1 }, [0x11], [0x36, 200]], width: 128, height: 160 }];
  assert.deepEqual(await p.trial(), { ok: true, known: true, chip: 6, bad: 0, first: 0 });
  assert.equal((await (await met({ ram: [1, 0x605, 3, 0x04000010] })).trial()).ok, false);
  assert.equal((await (await met({ ram: [0, 0, 0, 0] })).trial()).known, false);
  assert.equal(recognise(panels, 0, await p.panel({ select: 0 })), undefined);
  const mine = recognise(panels, 1, await p.panel({ select: 1 }));
  assert.equal(mine, panels[1]);
  assert.equal(recognise(panels, 0, [0x9307, 0, 0]), panels[0]);
  assert.equal(recognise(panels, 1, [0x9307, 0, 0]), undefined, 'at another place');
  p.dev.log.length = 0;
  await p.show(mine);
  assert.deepEqual(p.dev.log, [[19, 0, 0x11], [19, 0, 0x36], [19, 1, 200], [20, 128 << 16 | 160, 0], [21, 100, 0]]);
  const both = [{ ...panels[0], lines: [[22, 1], [28, 0]], light: 1 }, { ...panels[1], lines: [[22, 0], [28, 1]], light: 24 }];
  p.dev.log.length = 0;
  assert.deepEqual([recognise(both, 0, await p.panel(both[0])), recognise(both, 1, await p.panel(both[1]))], both);
  assert.deepEqual(p.dev.log, [[23, 22, 1], [23, 28, 0], [18, 0, 0], [23, 28, 1], [23, 22, 0], [18, 0, 0]], 'never both at once');
  p.dev.log.length = 0;
  await p.show(both[1], both);
  assert.deepEqual(p.dev.log.slice(0, 5), [[23, 1, 0], [23, 24, 1], [23, 28, 1], [23, 22, 0], [19, 0, 0x11]], 'the light goes to the one that is meant');
  const q = await met({ presses: [23, 0] });
  assert.deepEqual([(await q.keys([0, 23])).place, (await q.keys([0, 23])).place], [23, 0]);
  assert.equal(q.dev.log.at(-1)[1], 0b1001 << 8 | 0b10001);
});
test('the sound starts silent, and never without being switched off again', async () => {
  const p = await met();
  p.dev.log.length = 0;
  await p.speaker(1); await p.beeps(60); await p.sound(60);
  assert.deepEqual(await p.hear(), { sum: 900, steady: 850, peak: 700 });
  await p.soundOff();
  assert.deepEqual(p.dev.log.map(l => l.slice(1)), [[1, 0], [11, 1], [1, 60], [1, 0], [1, 60], [1, 0], [1, 60], [1, 0], [1, 60], [9, 0], [0, 0]]);
  assert.deepEqual(await p.jack(), { raw: 0, plugged: false, choice: 2650 });
});
test('our system is sent whole, with the passport in its place', { skip: !process.env.SIGMA_FLASH }, async () => {
  const image = new Uint8Array(20001), v = new DataView(image.buffer), dump = new Uint8Array(readFileSync(process.env.SIGMA_FLASH));
  image.forEach((_, i) => { if (i < 4096 || i > 12288) image[i] = i * 7; });
  v.setUint32(0x24, 0x544f4f42, true); v.setUint32(0x2c, 0x100000 + 12288, true); v.setUint32(0x30, 0x100000 + 8192, true);
  image.fill(0, 8192, 12288);
  const made = await ready(wasm, dump, image);
  assert.equal(Buffer.from(made.subarray(8192, 8196)).toString(), 'LPHN');
  // what was tried is written down, and the sum fits again
  const words = b => new Uint32Array(b.slice(8192, 12288).buffer), plain = words(made), more = words(await ready(wasm, dump, image, ['sound', 'jack', 'amplifierA']));
  for (const w of [plain, more]) assert.equal(w[2], w.subarray(3, w[1]).reduce((a, x) => (a << 3 | a >>> 29) + x >>> 0, w[1] - 3));
  assert.deepEqual([plain[3], more[3], more[1]], [0, 0b111000, plain[1]]);
  assert.ok(made.every((b, i) => (i >= 8192 && i < 12288) || b === image[i]));
  await assert.rejects(ready(wasm, dump, made), fails('other'), 'not twice');
  const p = await met({ part: true }), heard = [];
  await p.run(made, x => heard.push(x));
  assert.ok(Buffer.concat(p.dev.image).subarray(0, made.length).equals(Buffer.from(made)));
  assert.deepEqual([p.dev.log.at(-2), p.dev.log.at(-1), heard.at(-1) >= 1], [[32, 20001, 12288], [34, 0, 0], true]);
});
test('the page asks only for what there is, and the boot ROM only to start our reader', () => {
  const s = readFileSync(new URL('../web/phone.js', import.meta.url), 'utf8');
  assert.ok(![...s.matchAll(/packet\((\d+)/g)].some(m => ![0, 1, 2, 3, 4].includes(+m[1])));
  assert.ok([...s.matchAll(/#ask\((\d+)/g)].every(m => +m[1] <= 2 || +m[1] >= 16 && +m[1] <= 26 || +m[1] >= 32 && +m[1] <= 34 || +m[1] >= 48 && +m[1] <= 51));
});
// a made-up 4 MB phone
const LINE = 0x3a8000, old = (() => { let n = 9; return new Uint8Array(4 << 20).map(() => (n = Math.imul(n, 1664525) + 1013904223 >>> 0) >>> 24); })();
const system = (() => { const i = new Uint8Array(300001).map((_, i) => i * 11), v = new DataView(i.buffer); v.setUint32(0x24, 0x544f4f42, true); v.setUint32(0x28, 0x100400, true); return i; })();
const program = new Uint8Array(16384);
const alive = async (f, spoil) => { const p = new Phone(played(f, spoil)); await p.open(); await p.start(reader); await p.writer(program, LINE, f.length); return p; };
test('our system is written, the first sector last, and nothing of the phone itself', async () => {
  const f = old.slice(), p = await alive(f, { slip: true }), { image, order } = installed(old, system, LINE), heard = [];
  assert.deepEqual([order[0], order.at(-1), order.length], [0x100000, 0, 75]);
  assert.ok(ours(image) && !ours(old) && same(old, image, LINE));
  await p.write(image, LINE, order, x => heard.push(x));
  assert.equal(heard.at(-1), 1);
  assert.ok(await p.holds(image) && Buffer.from(f).equals(Buffer.from(image)));
  const v = new DataView(f.buffer);
  assert.deepEqual([v.getUint32(0x20, true), 8 + (v.getUint32(0, true) & 0xffffff) * 4], [0x36353632, 0x100400]);
  assert.ok(f.every((b, i) => i < 4096 || i >= 0x100000 && i < 0x100000 + 75 * 4096 || b === old[i]));
  // a second time nothing is left to do
  p.dev.written.length = 0; await p.write(image, LINE, order); assert.equal(p.dev.written.length, 0);
});
test('wherever it breaks off, the phone is known as begun and comes back whole', async () => {
  const { image, order } = installed(old, system, LINE);
  for (const cut of [1, 2, 40, 74]) {
    const f = old.slice();
    await assert.rejects((await alive(f, { cut })).write(image, LINE, order), e => e.name === 'NetworkError');
    assert.ok(ours(f), 'cut at ' + cut);
    assert.deepEqual([...f.subarray(0, 4096)], [...old.subarray(0, 4096)], 'its own start is still there');
    const back = restored(old, LINE);
    if (cut === 40) { await assert.rejects((await alive(f, { cut: 20 })).write(back.image, LINE, back.order), e => e.name === 'NetworkError'); assert.ok(ours(f), 'a restoration that broke off'); }
    const p = await alive(f); await p.write(back.image, LINE, back.order);
    assert.ok(Buffer.from(f).equals(Buffer.from(old)) && await p.holds(old));
  }
});
test('writing is rehearsed on an empty sector, which is empty again after it', async () => {
  const f = old.slice(); f.fill(255, 0x3a2000, 0x3a3000); const was = f.slice(), p = await alive(f);
  assert.equal(await p.rehearse(was, LINE), true);
  assert.deepEqual(p.dev.written, [0x3a2000, 0x3a2000]);
  assert.ok(Buffer.from(f).equals(Buffer.from(was)));
  assert.equal(await (await alive(old.slice())).rehearse(old, LINE), false);
  await assert.rejects((await alive(was.slice(), { worn: 0x3a2000 })).rehearse(was, LINE), fails('worn'));
});
test('what must not be written is refused', async () => {
  const { image, order } = installed(old, system, LINE);
  assert.throws(() => installed(image, system, LINE), fails('room'), 'over itself');
  assert.throws(() => restored(image, LINE), fails('room'), 'our system is no backup');
  assert.throws(() => installed(old, system, 0x398000), fails('room'), 'its own data where our settings go');
  assert.throws(() => installed(old, new Uint8Array(3 << 20), LINE), fails('room'));
  const other = old.slice(); other[LINE + 5000] ^= 1; assert.ok(!same(other, old, LINE));
  await assert.rejects(alive(old.slice(), { locked: true }), fails('locked'));
  await assert.rejects((await alive(old.slice(), { worn: 0x101000 })).write(image, LINE, order), fails('worn'));
  const p = await alive(old.slice()); await assert.rejects(p.write(image, LINE, [LINE]), fails('other')); assert.equal(p.dev.written, undefined);
});
test('what is no firmware is refused', async () => { await assert.rejects(profile(wasm, flash), fails('strange')); });
for (const [name, path, missing] of [['E281', process.env.STOCK_FLASH, []], ['Sigma', process.env.SIGMA_FLASH, []]]) {
  test(`the analyser in the browser: ${name}`, { skip: !path }, async () => {
    const p = await profile(wasm, new Uint8Array(readFileSync(path)));
    assert.deepEqual([p.flash_bytes, p.missing], [4 << 20, missing]);
  });
}
