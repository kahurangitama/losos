// Takes in the firmware of phones whose owners want them to be supported. A Cloudflare Worker with an R2 bucket, `FIRMWARE`.
//
//   PUT  /firmware/<sha256>   the flash without the owner's part, as `share.js` of the page cuts it
//   PUT  /calibration/<sha256>  the maker's records of that phone, its IMEI wiped by the page
//   POST /report/<sha256>     what the page found out about that phone, JSON
//
// There is no way to read anything back: that is done in the dashboard of Cloudflare, by the owner of the bucket. No address is kept.
const PAGES = ['https://kahurangitama.github.io', 'http://localhost:8765', 'http://127.0.0.1:8765'];
const MIB = 1 << 20, MOST = 4 * MIB, REPORT = 64 * 1024, RECORDS = 32 * 1024;
/** So the free 10 GB can never be passed, nor filled in a day by one joker. */
export const LIMITS = { all: 1000, day: 100 };

const words = { 201: 'thank you', 200: 'known already', 400: 'not the firmware of such a phone', 403: 'not from our page', 404: 'nothing here', 405: 'nothing here', 409: 'firmware first', 413: 'too large', 429: 'full for today', 507: 'full' };
const today = () => new Date().toISOString().slice(0, 10);

async function take(request, bucket) {
  const [, what, sum, more] = new URL(request.url).pathname.split('/');
  if (more !== undefined || !/^[0-9a-f]{64}$/.test(sum ?? '')) return 404;
  const length = Number(request.headers.get('content-length'));
  if (what === 'firmware' && request.method === 'PUT') {
    if (!(length > 0) || length > MOST) return 413;
    if (await bucket.head(`firmware/${sum}.bin`)) return 200;
    const d = await request.arrayBuffer();
    // whole sectors, the word that the boot ROM wants, and shorter than the chip: the owner's part has to be gone
    if (d.byteLength !== length || length < MIB || length % 4096 || (length & (length - 1)) === 0 || new DataView(d).getUint32(0x20, true) !== 0x36353632) return 400;
    // lists are what R2 counts as dear: only for what looks right, and one alone on a day that is full
    if ((await bucket.list({ prefix: `days/${today()}/`, limit: LIMITS.day })).objects.length >= LIMITS.day) return 429;
    if ((await bucket.list({ prefix: 'firmware/', limit: LIMITS.all })).objects.length >= LIMITS.all) return 507;
    try {
      await bucket.put(`firmware/${sum}.bin`, d, { sha256: sum }); // R2 refuses it if the sum is another
    } catch { return 400; }
    await bucket.put(`days/${today()}/${sum}`, '');
    return 201;
  }
  if (what === 'calibration' && request.method === 'PUT') {
    if (!(length > 0) || length > RECORDS) return 413;
    if (!await bucket.head(`firmware/${sum}.bin`)) return 409;
    if (await bucket.head(`calibration/${sum}.bin`)) return 200; // that of one phone is enough
    const d = await request.arrayBuffer();
    if (d.byteLength !== length || length < 1024) return 400;
    await bucket.put(`calibration/${sum}.bin`, d);
    return 201;
  }
  if (what === 'report' && request.method === 'POST') {
    if (!(length > 0) || length > REPORT) return 413;
    if (!await bucket.head(`firmware/${sum}.bin`)) return 409;
    let report;
    try { report = await request.json(); } catch { return 400; }
    if (typeof report !== 'object' || !report) return 400;
    // one of each kind for a phone's firmware; a later one takes its place
    await bucket.put(`reports/${sum}-${report.trial ? 'trial' : 'profile'}.json`, JSON.stringify(report, null, 1), { httpMetadata: { contentType: 'application/json' } });
    return 201;
  }
  return 405;
}

export default {
  async fetch(request, env) {
    const page = request.headers.get('origin'), ours = PAGES.includes(page);
    const headers = { 'content-type': 'text/plain', vary: 'origin', ...(ours && { 'access-control-allow-origin': page, 'access-control-allow-methods': 'PUT, POST', 'access-control-allow-headers': 'content-type', 'access-control-max-age': '86400' }) };
    if (request.method === 'OPTIONS') return new Response(null, { status: ours ? 204 : 403, headers });
    const status = ours ? await take(request, env.FIRMWARE) : 403;
    return new Response(words[status], { status, headers });
  },
};
