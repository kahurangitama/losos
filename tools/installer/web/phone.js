// The phone on the cable: the boot ROM takes our program into internal RAM; it gives the flash and tries our start, the panel and the keys.
// Nothing here can write to a phone's flash.
export const IDS = { vendorId: 0x1782, productId: 0x4d00 };
const READER_AT = 0x40004000, FLASH = 0x10000000, MAGIC = 0x3144524c, BLOCK = 4096, MIB = 1 << 20;
const ACK = 0x80, VERSION = 0x81;

const wait = ms => new Promise(r => setTimeout(r, ms));
/** What went wrong, by a word the page has a sentence for. */
export class Trouble extends Error {
  constructor(kind, detail = '') { super(kind + (detail && ': ' + detail)); this.kind = kind; }
}
function within(ms, work, kind) {
  let t;
  return Promise.race([work, new Promise((_, no) => { t = setTimeout(() => no(new Trouble(kind)), ms); })]).finally(() => clearTimeout(t));
}

function crc(d) { // CRC-16/XMODEM, what the boot ROM asks for
  let c = 0;
  for (const b of d) { c ^= b << 8; for (let i = 0; i < 8; i++) c = c & 0x8000 ? (c << 1 ^ 0x1021) & 0xffff : c << 1 & 0xffff; }
  return c;
}
export function frame(d) {
  const c = crc(d), out = [0x7e];
  for (const b of [...d, c >> 8, c & 255]) b === 0x7e || b === 0x7d ? out.push(0x7d, b ^ 0x20) : out.push(b);
  return new Uint8Array([...out, 0x7e]);
}
export function unframe(d) {
  const out = [];
  for (let i = 1; i < d.length - 1; i++) out.push(d[i] === 0x7d ? d[++i] ^ 0x20 : d[i]);
  const n = out.length - 2, body = out.slice(0, n);
  if (n < 4 || crc(body) !== (out[n] << 8 | out[n + 1])) throw new Trouble('noise');
  return { code: body[0] << 8 | body[1], data: new Uint8Array(body.slice(4, 4 + (body[2] << 8 | body[3]))) };
}
const be = (...w) => w.flatMap(v => [v >>> 24, v >>> 16 & 255, v >>> 8 & 255, v & 255]);
const packet = (kind, data = []) => [kind >> 8, kind & 255, data.length >> 8, data.length & 255, ...data];

/** The sum that the reader makes too. */
export function sum(words, a = 1, b = 0) {
  for (let i = 0; i < words.length; i++) { a = a + words[i] >>> 0; b = b + a >>> 0; }
  return { a, b, sum: (a ^ (b << 16 | b >>> 16)) >>> 0 };
}

export class Phone {
  constructor(dev) { this.dev = dev; }

  async open() {
    await this.dev.open();
    if (!this.dev.configuration) await this.dev.selectConfiguration(1);
    await this.dev.claimInterface(0);
    const ends = this.dev.configuration.interfaces[0].alternate.endpoints.filter(e => e.type === 'bulk');
    this.out = ends.find(e => e.direction === 'out').endpointNumber;
    this.in = ends.find(e => e.direction === 'in').endpointNumber;
  }
  async close() { try { await this.dev.close(); } catch { /* it is gone already */ } }

  async #send(d) {
    const r = await within(5000, this.dev.transferOut(this.out, d), 'silent');
    if (r.status !== 'ok' || r.bytesWritten !== d.length) throw new Trouble('noise', 'write ' + r.status);
  }
  async #take(ms) {
    const r = await within(ms, this.dev.transferIn(this.in, 8192), 'silent');
    if (r.status !== 'ok') throw new Trouble('noise', 'read ' + r.status);
    return new Uint8Array(r.data.buffer, r.data.byteOffset, r.data.byteLength);
  }

  async #rom(body, expected = ACK) {
    await this.#send(frame(body));
    let got = [];
    do got.push(...await this.#take(5000)); while (got.length < 2 || got.at(-1) !== 0x7e);
    const r = unframe(got);
    if (r.code !== expected) throw new Trouble('refused', r.code.toString(16));
    return r.data;
  }

  /** From the boot ROM to our reader. */
  async start(reader) {
    await this.#rom([0, 0x7e], VERSION);
    await this.#rom(packet(0));
    let total = 0;
    for (const b of reader) total = total + b >>> 0;
    await this.#rom(packet(1, be(READER_AT, reader.length, total)));
    for (let i = 0; i < reader.length; i += 1024) await this.#rom(packet(2, [...reader.subarray(i, i + 1024)]));
    await this.#rom(packet(3));
    await this.#rom(packet(4, be(READER_AT)));
    await wait(300);
    const id = await this.#ask(0, 0, 0, 12);
    if (id[1] !== 0x53433635 || id[0] >>> 16 !== 0x3632) throw new Trouble('chip', [...id].map(x => x.toString(16)).join(' '));
  }

  async #ask(what, at, n, bytes, ms = 5000, more = new Uint8Array(0)) {
    const all_ = new Uint8Array(16 + more.length);
    all_.set(new Uint8Array(new Uint32Array([MAGIC, what, at, n]).buffer));
    all_.set(more, 16);
    await this.#send(all_);
    const all = new Uint8Array(16 + bytes);
    let have = 0;
    while (have < all.length) {
      const part = await this.#take(ms);
      if (have + part.length > all.length) throw new Trouble('noise', 'too long');
      all.set(part, have);
      have += part.length;
    }
    const w = new Uint32Array(all.buffer);
    if (w[1] !== what || w[2] !== at || w[3] !== n) throw new Trouble('noise', 'another answer');
    this.told = w[0];
    return w.subarray(4);
  }
  async #block(at) {
    const w = await this.#ask(1, FLASH + at, BLOCK, BLOCK);
    if (sum(w).sum !== this.told) throw new Trouble('noise', 'sum');
    return w;
  }

  /** How large the flash is: behind its end the beginning comes again. */
  async size() {
    for (let n = 2 * MIB; n < 16 * MIB; n *= 2) {
      let same = true;
      for (let k = 0; k < 8 && same; k++) {
        const at = k * (n / 8) + (k * 7 & 15) * BLOCK, a = (await this.#block(at)).slice(), b = await this.#block(n + at);
        same = a.every((v, i) => v === b[i]);
      }
      if (same) return n;
    }
    return 16 * MIB;
  }

  /** The whole flash. Read once, then summed up once more by the phone itself. `told(0..1)` hears how far it is. */
  async read(size, told = () => {}) {
    const all = new Uint32Array(size / 4);
    for (let at = 0; at < size; at += BLOCK) {
      all.set(await this.#block(at), at / 4);
      told((at + BLOCK) / size * 0.9);
    }
    const step = 256 * 1024;
    for (let at = 0; at < size; at += step) {
      await this.#ask(2, FLASH + at, step, 0, 20000);
      if (sum(all.subarray(at / 4, (at + step) / 4)).sum !== this.told) throw new Trouble('unsteady');
      told(0.9 + (at + step) / size * 0.1);
    }
    return new Uint8Array(all.buffer);
  }

  // ---- what our system will do on this phone, tried without writing it there; the flash cannot be read after `trial`

  /** Our own start: clocks and external RAM. */
  async trial() {
    const [ok, note, bad, first] = await this.#ask(16, 0, 0, 16, 60000);
    return { ok: ok === 1 && bad === 0, known: ok === 1, chip: note >>> 8 & 31, bad, first };
  }
  async pins(list) { for (const [a, v] of list) await this.#ask(17, Number(a), v, 0); }
  /** Choose one of two panels on the same bus. The one that is not meant is let go first. */
  async #choose(lines) { for (const [g, v] of [...lines].sort((a, b) => b[1] - a[1])) await this.#ask(23, g, v, 0); }
  /** The lines as the vendor's software leaves them right after its start: some boards switch the light or the panels with them. */
  async lines(list = []) { for (const [g, v] of list) if (g > 0 && g < 64) await this.#ask(23, g, v, 0); }
  /** What a panel says it is: three numbers. With lines to choose by, both hang on the first chip select. */
  async panel({ select, lines = [] }) { await this.#choose(lines); return [...await this.#ask(18, lines.length ? 0 : select, 0, 12)]; }
  /** The commands of a profile's panel, a test picture, light. */
  async show(p, all = [p]) {
    // two panels may share one light: only the one that is meant gets it
    for (const l of new Set(all.map(x => x.light))) if (l != null && l !== p.light) await this.#ask(23, l, 0, 0);
    if (p.light != null) await this.#ask(23, p.light, 1, 0);
    await this.#choose(p.lines ?? []);
    for (const s of p.init) {
      if (s.wait) { await wait(s.wait); continue; }
      for (const [i, b] of s.entries()) await this.#ask(19, i ? 1 : 0, b, 0);
    }
    await this.#ask(20, (p.width << 16 | p.height) >>> 0, 0, 0, 20000);
    await this.light(100);
  }
  /** The light as the vendor's software switches it on: the bare value of its first steps. */
  async oldLight() { for (const v of [2, 4, 6, 8]) { await this.#ask(21, 1000 + v, 0, 0); await wait(20); } }
  /** Registers of the analog die: light, supplies, charger. */
  async analog() {
    const all = {};
    for (let a = 0x82001400; a < 0x82001600; a += 4) all[a.toString(16)] = (await this.#ask(24, a, 0, 4))[0];
    return all;
  }
  /** The tone on the loudspeaker, 0 = silent. The program in the phone lets no more than 1000 through, about as loud as music at its most. */
  async sound(level) { await this.#ask(25, 1, level, 32, 20000); }
  /** Loudspeaker ready and silent. The chip has two amplifiers for it, a board uses one: 1 = B, 0 = A. */
  async speaker(amplifier) { await this.sound(0); await this.#ask(25, 11, amplifier, 32, 20000); }
  /** How loud the tone is at the phone's own microphone, whatever anybody says to hear. */
  async hear() { const [, sum, steady, peak] = await this.#ask(25, 9, 0, 32, 20000); return { sum, steady, peak }; }
  async soundOff() { await this.#ask(25, 0, 0, 32, 20000); }
  /** Three short tones. */
  async beeps(level) { for (let i = 0; i < 3; i++) { await this.sound(level); await wait(250); await this.sound(0); await wait(150); } }
  /** The headset detector and the reading by which the vendor's software chooses the amplifier. */
  async jack() { const [raw, plugged, choice] = await this.#ask(26, 0, 0, 12); return { raw, plugged: plugged === 1, choice }; }
  /** Our system from the phone's external RAM: nothing of it goes to the flash, and without power it is gone. After `trial`. */
  async run(image, told = () => {}) {
    const len = image.length, stays = new DataView(image.buffer, image.byteOffset).getUint32(0x2c, true) - 0x100000;
    await this.#ask(32, len, stays, 0);
    for (let at = 0; at < len; at += BLOCK) {
      const part = new Uint8Array(Math.min(BLOCK, len - at + 3 & ~3));
      part.set(image.subarray(at, at + BLOCK));
      const good = sum(new Uint32Array(part.buffer)).sum;
      for (let i = 0; ; i++) {
        await this.#ask(33, at, part.length, 0, 5000, part);
        if (this.told === good) break;
        if (i === 2) throw new Trouble('noise', 'part');
      }
      told((at + part.length) / len);
    }
    await this.#ask(34, 0, 0, 0);
  }
  async light(percent) { await this.#ask(21, percent, 0, 0); }
  /** `places`: those of the profile. Gives the place pressed last, or null, and how often one was pressed. */
  async keys(places) {
    const rows = places.reduce((m, p) => m | 1 << p % 5, 0), columns = places.reduce((m, p) => m | 1 << Math.floor(p / 5), 0);
    const [last, presses, power] = await this.#ask(22, rows << 8 | columns, 0, 12);
    return { place: last ? last - 1 : null, presses, power: power === 1 };
  }
}

/** Which panel of a profile this is, by what it answered. Only one that is recognised may get commands: those of another could harm it. */
export function recognise(panels, select, answers) {
  const told = answers.map(a => a.toString(16).padStart(8, '0'));
  const sends = p => new Set((p.init ?? []).filter(Array.isArray).map(s => s[0]));
  const kinds = [
    ['GC9106', /9106/, () => false], ['GC9307', /9307/, s => s.has(0xfe) && s.has(0xc9) && s.has(0xc3)],
    ['ST7735', /7735|7c89f0/, () => false], ['ST7789', /7789|8552/, s => s.has(0xb7) && s.has(0xbb) && s.has(0xc4)],
  ];
  const kind = kinds.find(k => told.some(t => k[1].test(t)));
  return kind && panels.find(p => p.init && p.select === select && (p.name?.startsWith(kind[0]) || !p.name && kind[2](sends(p))));
}

async function analyser(wasm, dump, what) {
  const { instance: { exports: x } } = await WebAssembly.instantiate(wasm, {});
  const at = x.buffer(dump.length);
  new Uint8Array(x.memory.buffer, at, dump.length).set(dump);
  const r = x[what](at, dump.length), [n, good] = new Uint32Array(x.memory.buffer.slice(r, r + 8));
  const out = new Uint8Array(x.memory.buffer, r + 8, n).slice();
  if (!good) throw new Trouble('strange', new TextDecoder().decode(out));
  return out;
}
/** What the phone is made of: the analyser in WebAssembly. */
export async function profile(wasm, dump) { return JSON.parse(new TextDecoder().decode(await analyser(wasm, dump, 'profile'))); }
/** Parts of a passport that are used only once they were tried (`Part` in os/hal/src/phone.rs). */
export const PARTS = { sound: 3, jack: 4, amplifierA: 5 };
function tried(pass, parts) {
  const w = new Uint32Array(pass.slice().buffer), n = w[1];
  for (const p of parts) w[3] |= 1 << PARTS[p];
  w[2] = w.subarray(3, n).reduce((a, x) => (a << 3 | a >>> 29) + x >>> 0, n - 3);
  return new Uint8Array(w.buffer);
}
/** Our system made ready for that phone: its passport goes to the place that the image names at 0x30. `parts`: names of `PARTS`. */
export async function ready(wasm, dump, image, parts = []) {
  const pass = tried(await analyser(wasm, dump, 'passport'), parts), v = new DataView(image.buffer, image.byteOffset), at = v.getUint32(0x30, true) - 0x100000;
  if (v.getUint32(0x24, true) !== 0x544f4f42 || at < 0 || at + 4096 > image.length || image.subarray(at, at + 4096).some(b => b)) throw new Trouble('other', 'image');
  const out = image.slice();
  out.set(pass, at);
  return out;
}
