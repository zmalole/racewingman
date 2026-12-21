// Writes a deterministic synthetic ride to fixtures/synthetic-ride.fit for the FIT parsing tests.
// Usage: node tools/make-fit.mjs   (then `node tools/golden.mjs` to refresh fixtures/golden/parse.json)
//
// 40 min at 1 Hz with warm-up, sprint, 1/5/20-min efforts and recovery, so MMP and the CP fit have data.
// It also covers the parser's less common paths: compressed-timestamp headers, invalid sentinel
// values, a string field, developer fields and enhanced_altitude.
import { writeFileSync } from 'node:fs';

const out = new URL('../fixtures/synthetic-ride.fit', import.meta.url);

// FIT base types
const ENUM = 0x00,
  U8 = 0x02,
  STR = 0x07,
  U16 = 0x84,
  S32 = 0x85,
  U32 = 0x86,
  U32Z = 0x8c;
const SIZE = { [ENUM]: 1, [U8]: 1, [U16]: 2, [S32]: 4, [U32]: 4, [U32Z]: 4 };

const bytes = [];
const put = (n, size, signed = false) => {
  const b = Buffer.alloc(size);
  if (size === 1) signed ? b.writeInt8(n) : b.writeUInt8(n);
  else if (size === 2) b.writeUInt16LE(n);
  else signed ? b.writeInt32LE(n) : b.writeUInt32LE(n);
  bytes.push(...b);
};
const putStr = (s, size) => {
  const b = Buffer.alloc(size);
  b.write(s, 'ascii');
  bytes.push(...b);
};

// fields: [num, baseType, size?]; dev: [[fieldNum, size, devIndex]]
const defs = {};
function define(local, global, fields, dev = []) {
  bytes.push(0x40 | (dev.length ? 0x20 : 0) | local, 0, 0);
  put(global, 2);
  bytes.push(fields.length);
  for (const [num, bt, sz] of fields) bytes.push(num, sz ?? SIZE[bt], bt);
  if (dev.length) {
    bytes.push(dev.length);
    for (const d of dev) bytes.push(...d);
  }
  defs[local] = { fields, dev };
}
// values keyed by field num; missing → invalid sentinel. `compressedTs` → compressed header.
function data(local, values, { compressedTs = null, devBytes = [] } = {}) {
  bytes.push(compressedTs == null ? local : 0x80 | (local << 5) | (compressedTs & 0x1f));
  for (const [num, bt, sz] of defs[local].fields) {
    const size = sz ?? SIZE[bt];
    const v = values[num];
    if (bt === STR) putStr(v ?? '', size);
    else if (bt === S32) put(v ?? 0x7fffffff, 4, true);
    else put(v ?? (size === 1 ? 0xff : size === 2 ? 0xffff : 0xffffffff), size);
  }
  bytes.push(...devBytes);
}

// Deterministic noise (LCG).
let seed = 12345;
const noise = (amp) => {
  seed = (seed * 1103515245 + 12345) % 2147483648;
  return Math.round(((seed / 2147483648) * 2 - 1) * amp);
};

const T0 = 1_100_000_000; // FIT epoch seconds
const N = 2400;
const target = (i) =>
  i < 600
    ? 140 + i / 10 // warm-up 140 → 200 W
    : i < 610
      ? 820 // 10 s sprint
      : i < 780
        ? 150
        : i < 840
          ? 450 // 1 min
          : i < 1020
            ? 150
            : i < 1320
              ? 330 // 5 min
              : i < 1500
                ? 150
                : i < 2300
                  ? 265 // ~13 min tempo
                  : 120; // cool-down

// file_id: type, manufacturer (255 = development), product, serial, time_created, product_name (string)
define(0, 0, [
  [0, ENUM],
  [1, U16],
  [2, U16],
  [3, U32Z],
  [4, U32],
  [8, STR, 12],
]);
data(0, { 0: 4, 1: 255, 2: 1, 3: 1, 4: T0, 8: 'Synthetic' });
// user_profile: weight (kg * 10)
define(2, 3, [[4, U16]]);
data(2, { 4: 700 });

// record, full: timestamp, lat, lon, altitude, heart_rate, distance, power
const full = [
  [253, U32],
  [0, S32],
  [1, S32],
  [2, U16],
  [3, U8],
  [5, U32],
  [7, U16],
];
define(3, 20, full);
// record without timestamp, for compressed-timestamp headers (local type must be 0..3)
define(1, 20, full.slice(1));
// record with enhanced_altitude and one developer field
define(
  4,
  20,
  [
    [253, U32],
    [0, S32],
    [1, S32],
    [78, U32],
    [3, U8],
    [5, U32],
    [7, U16],
  ],
  [[0, 2, 0]],
);

const semi = 2 ** 31 / 180;
let dist = 0,
  hr = 110;
for (let i = 0; i < N; i++) {
  const t = T0 + i;
  const p = Math.max(0, Math.round(target(i)) + noise(12));
  dist += 5 + p / 60;
  hr += (95 + p * 0.28 - hr) / 25;
  const alt = 120 + 18 * Math.sin(dist / 1800) + 6 * Math.sin(dist / 430);
  const lat = 45 + (dist / 111_320) * 0.6,
    lon = 10 + (dist / 78_850) * 0.8;
  const v = {
    253: t,
    0: Math.round(lat * semi),
    1: Math.round(lon * semi),
    2: Math.round((alt + 500) * 5),
    78: Math.round((alt + 500) * 5),
    3: Math.round(hr + noise(2)),
    5: Math.round(dist * 100),
    7: p,
  };
  if (i % 397 === 200) delete v[7]; // dropped power sample
  if (i % 523 === 300) delete v[3]; // dropped heart-rate sample
  if (i >= 100 && i < 200) data(1, v, { compressedTs: t });
  else if (i >= 1200 && i < 1500) data(4, v, { devBytes: [i & 0xff, i >> 8] });
  else data(3, v);
}

// Header (14 bytes, with CRC) + records + file CRC.
const CRC = [
  0x0000, 0xcc01, 0xd801, 0x1400, 0xf001, 0x3c00, 0x2800, 0xe401, 0xa001, 0x6c00, 0x7800, 0xb401, 0x5000, 0x9c01, 0x8801, 0x4400,
];
const crc = (buf) => {
  let c = 0;
  for (const b of buf) {
    let t = CRC[c & 0xf];
    c = (c >> 4) & 0x0fff;
    c = c ^ t ^ CRC[b & 0xf];
    t = CRC[c & 0xf];
    c = (c >> 4) & 0x0fff;
    c = c ^ t ^ CRC[(b >> 4) & 0xf];
  }
  return c;
};
const header = Buffer.alloc(14);
header.writeUInt8(14, 0);
header.writeUInt8(0x20, 1); // protocol 2.0
header.writeUInt16LE(2132, 2); // profile 21.32
header.writeUInt32LE(bytes.length, 4);
header.write('.FIT', 8, 'ascii');
header.writeUInt16LE(crc(header.subarray(0, 12)), 12);
const body = Buffer.concat([header, Buffer.from(bytes)]);
const tail = Buffer.alloc(2);
tail.writeUInt16LE(crc(body));
writeFileSync(out, Buffer.concat([body, tail]));
console.log('wrote', out.pathname, body.length + 2, 'bytes,', N, 'records');
