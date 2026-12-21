// Generates reference outputs from the original planner artifact JS (fixtures/planner-artifact.html)
// so the Rust port in crates/core can be checked for parity. Usage: node tools/golden.mjs
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import vm from 'node:vm';

const root = new URL('../fixtures/', import.meta.url);
const html = readFileSync(new URL('planner-artifact.html', root), 'utf8');
const scripts = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map((m) => m[1]);
const coreJs = scripts.find((s) => s.includes('const Core ='));
const uiJs = scripts.find((s) => s.includes('function planJson'));

// Pull a top-level definition out of the UI script by name (brace-matched).
function grab(src, head) {
  const i = src.indexOf(head);
  if (i < 0) throw new Error('not found: ' + head);
  let j = src.indexOf('{', i),
    depth = 0;
  // single-line `const x = ...;` definitions without a leading block
  const lineEnd = src.indexOf('\n', i);
  if (j > lineEnd && !head.startsWith('function')) return src.slice(i, lineEnd);
  for (; j < src.length; j++) {
    if (src[j] === '{') depth++;
    else if (src[j] === '}' && --depth === 0) break;
  }
  let end = j + 1;
  if (!head.startsWith('function')) end = src.indexOf('\n', end); // include trailing `;`
  return src.slice(i, end);
}
const pieces = [
  'const DEF_MMP',
  'const DEF =',
  'const PASS_SRC',
  'const fmtT',
  'const fmtD',
  'const km',
  'const esc',
  'function routeFromAlt',
  'function ensureCP',
  'const inAtk',
  'const startP',
  'function planAttacks',
  'function suggestAttacks',
  'function pickSprint',
  'const TT',
  'function buildTactics',
  'function planJson',
].map((h) => grab(uiJs, h).replace(/^(const|let) /, 'var '));

const ctx = vm.createContext({
  console,
  Math,
  JSON,
  Number,
  String,
  Object,
  Array,
  Map,
  Error,
  isFinite,
  Float64Array,
  Uint8Array,
  DataView,
  Date,
});
vm.runInContext(coreJs.replace(/^const /gm, 'var '), ctx);
vm.runInContext('var st, R, S, S0g, ATK = [], T = [];\n' + pieces.join('\n'), ctx);

function run(over) {
  return vm.runInContext(
    `(() => {
    st = { ...DEF, mmp: Core.mergeMmp([DEF_MMP, DEF_MMP]), routeSrc: ROUTE_SRC, routeAlt: ROUTE_ALT, cp: null, wp: null, attacks: [] };
    Object.assign(st, ${JSON.stringify(over)});
    if (st.routeAltFrom) { st.routeAlt = st.routeAltFrom; delete st.routeAltFrom; }
    ensureCP();
    R = Core.repeatRoute(routeFromAlt(st.routeAlt), st.laps);
    const PP = { mass: st.mass, bike: st.bike, cp: st.cp, wp: st.wp * 1000, mmp: st.mmp, packWkg: st.pack, aggr: +st.aggr, draft: st.draft, cda: +st.cda, crr: 0.004, start: st.startD > 0 ? { d: st.startD, p: startP() } : null };
    S0g = Core.simulate(R, PP);
    ATK = planAttacks(S0g);
    S = ATK.length ? Core.simulate(R, { ...PP, attacks: ATK.filter(Boolean) }) : S0g;
    S.climbs.forEach((c, i) => c.n = i + 1);
    buildTactics();
    const inputs = { pack: st.pack, aggr: +st.aggr, laps: st.laps, draft: st.draft, mass: st.mass, bike: st.bike, cp: st.cp, wp: st.wp,
      cda: +st.cda, startD: st.startD, mmp: st.mmp, routeSrc: st.routeSrc, routeAlt: st.routeAlt, attacks: st.attacks };
    return { inputs, plan: JSON.parse(planJson()),
      sim: { time: S.time, minW: S.minW, minAt: S.minAt, wEnd: S.wEnd, ifFlat: S.ifFlat, sprint: S.sprint,
        climbs: S.climbs.map(c => ({ n: c.n, x: c.x, len: c.len, gain: c.gain, g: c.g, t: c.t, pUser: c.pUser, pct: c.pct, cost: c.cost, wAfter: c.wAfter, risk: c.risk })) },
      attacks: ATK, pickSprint: pickSprint(), startP: startP(), suggest: suggestAttacks() };
  })()`,
    ctx,
  );
}

// Route parsing golden: GPX fixture → routeAlt exactly as the planner's file handler does it.
const toAlt = (route) =>
  route.segs.map((s) => Math.round(s.alt * 10) / 10).concat([Math.round((route.segs.at(-1).alt + route.segs.at(-1).g * 50) * 10) / 10]);
const gpx = readFileSync(new URL('sample-race.gpx', root), 'utf8');
const gpxRoute = ctx.Core.buildRoute(ctx.Core.parseGpx(gpx));
const gpxAlt = toAlt(gpxRoute);

const fitBuf = readFileSync(new URL('synthetic-ride.fit', root));
const fit = ctx.Core.parseFit(fitBuf.buffer.slice(fitBuf.byteOffset, fitBuf.byteOffset + fitBuf.byteLength));
const series = ctx.Core.powerSeries(fit.recs);
const fitMmp = ctx.Core.mmp(series);

const out = new URL('golden/', root);
mkdirSync(out, { recursive: true });
const w = (name, obj) => writeFileSync(new URL(name, out), JSON.stringify(obj, null, 1) + '\n');

w('parse.json', {
  gpx: { total: gpxRoute.total, gain: gpxRoute.gain, alt: gpxAlt },
  fit: {
    n: fit.recs.length,
    first: fit.recs[0],
    last: fit.recs.at(-1),
    weight: fit.info.weight,
    manufacturer: fit.info.manufacturer,
    seriesLen: series.length,
    mmp: fitMmp,
    fitCP: ctx.Core.fitCP(fitMmp),
    routeTotal: ctx.Core.buildRoute(fit.recs).total,
  },
});

const cases = {
  default: {},
  laps2_nodraft: { laps: 2, draft: false, cda: '0.27', aggr: '1.08' },
  attacks: {
    attacks: [
      { km: 5, d: 20 },
      { km: 12.3, d: 45 },
    ],
    startD: 0,
  },
  gpx0612: { routeAltFrom: gpxAlt, routeSrc: 'sample-race.gpx', pack: 3.0, aggr: '0.92', mass: 70, bike: 7.5 },
};
for (const [name, over] of Object.entries(cases)) {
  const r = run(over);
  w(`case-${name}.json`, r);
  console.log(name.padEnd(14), 'time', r.sim.time.toFixed(1), 'zones', r.plan.tactics.length, 'climbs', r.sim.climbs.length);
}
console.log('gpx total', gpxRoute.total, 'fit recs', fit.recs.length, 'mmp 300s', fitMmp[300]);
