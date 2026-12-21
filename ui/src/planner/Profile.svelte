<script lang="ts">
  import { dec, fmtKm, fmtT, gradeVar } from '../shared/format';
  import type { PlannerOutput } from '../shared/types';
  import { TT } from './zones';

  let { out }: { out: PlannerOutput } = $props();

  const PL = 40,
    PR = 10;
  let pw = $state(0),
    ph = $state(0),
    tw = $state(0),
    th = $state(0),
    ww = $state(0),
    wh = $state(0);
  let wrapW = $state(0),
    tipW = $state(0);

  const R = $derived(out.route),
    S = $derived(out.sim),
    T = $derived(out.zones);
  const W0 = $derived(out.wp * 1000);
  const X = (x: number, W: number) => PL + (x / R.total) * (W - PL - PR);

  // ---- profile ----
  const prof = $derived.by(() => {
    const W = pw,
      H = ph;
    if (!W || !H) return null;
    const segs = R.segs,
      pad = { t: 34, b: 24 };
    const alts = segs.map((s) => s.alt),
      lo = Math.min(...alts),
      hi = Math.max(...alts),
      span = Math.max(hi - lo, 40);
    const Y = (a: number) => pad.t + (1 - (a - lo) / span) * (H - pad.t - pad.b);
    const base = H - pad.b,
      x = (v: number) => X(v, W);
    const areas = segs.map((a) => {
      const x1 = x(a.x),
        x2 = x(a.x + a.len);
      return { d: `M${x1} ${base}L${x1} ${Y(a.alt)}L${x2} ${Y(a.alt + a.g * a.len)}L${x2} ${base}Z`, c: gradeVar(a.g) };
    });
    const line = segs.map((a, i) => (i ? 'L' : 'M') + x(a.x) + ' ' + Y(a.alt)).join('');
    const step = R.total > 60000 ? 10000 : R.total > 25000 ? 5000 : R.total > 8000 ? 2000 : 1000;
    const ticks: number[] = [];
    for (let v = 0; v <= R.total; v += step) if (!(W < 520 && (v / step) % 2)) ticks.push(v);
    const bands = T.filter((o) => o.type === 'attack' || o.type === 'weak' || o.type === 'hard').map((o) => ({
      x: x(o.x0),
      w: Math.max(2, x(o.x1) - x(o.x0)),
      fill: o.type === 'attack' ? '#7c3aed' : o.type === 'weak' ? 'var(--r)' : 'var(--o)',
      op: o.type === 'attack' ? 0.25 : 0.13,
    }));
    const spZ = T.find((o) => o.type === 'sprint'),
      posZ = [...T].reverse().find((o) => o.type === 'pos');
    const posX = posZ && spZ && posZ.x1 === spZ.x0 ? x(posZ.x0) : null;
    const spX = spZ ? x(spZ.x0) : null;
    const climbs = S.climbs.map((c) => {
      const top = segs[c.i1],
        cx = x((c.x + top.x + top.len) / 2);
      const cy = Math.max(13, Y(Math.max(...segs.slice(c.i0, c.i1 + 1).map((z) => z.alt))) - 16);
      return { cx, cy, n: c.n, col: c.risk === 'high' ? 'var(--r)' : 'var(--ink)' };
    });
    return { W, H, pad, base, areas, line, ticks, x, lo, span, Y, bands, posX, spX, climbs };
  });

  // ---- tactics strip ----
  const strip = $derived.by(() => {
    if (!tw || !th) return [];
    return T.map((o) => {
      const x0 = X(o.x0, tw),
        w = Math.max(1, X(o.x1, tw) - x0),
        lbl = TT[o.type].s;
      return {
        x0,
        w,
        c: TT[o.type].c,
        op: o.type === 'wheel' ? 0.5 : 1,
        lbl: w > lbl.length * 7 + 8 ? lbl : '',
        ink: o.type === 'wheel' || o.type === 'rec' ? 'var(--ink)' : o.type === 'sprint' ? 'var(--bg)' : '#fff',
      };
    });
  });

  // ---- W′ ----
  const wb = $derived.by(() => {
    const W = ww,
      H = wh;
    if (!W || !H) return null;
    const pad = { t: 8, b: 8 },
      mn = Math.min(0, S.minW);
    const Y = (w: number) => pad.t + (1 - (w - mn) / (W0 - mn)) * (H - pad.t - pad.b);
    return {
      W,
      Y,
      mn,
      pts: S.trace.map((p) => `${X(p.x, W)},${Y(p.w)}`).join(' '),
      mx: X(S.minAt, W),
      my: Y(S.minW),
    };
  });

  // ---- cursor ----
  let cur = $state<number | null>(null);
  const tip = $derived.by(() => {
    if (cur == null || !pw) return null;
    const x = ((cur - PL) / (pw - PL - PR)) * R.total;
    const i = Math.min(R.segs.length - 1, Math.max(0, Math.floor(x / 50))),
      s = R.segs[i],
      tr = S.trace[i];
    const z = T.find((o) => x >= o.x0 && x < o.x1) || T[T.length - 1];
    return { x, alt: s.alt + s.g * (x - s.x), g: s.g, tr, z };
  });
  const tipLeft = $derived(cur == null ? 0 : cur + 12 + tipW > wrapW ? Math.max(0, cur - 12 - tipW) : cur + 12);

  function move(e: PointerEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect(),
      px = e.clientX - r.left;
    cur = px < PL || px > pw - PR ? null : px;
  }
</script>

<section class="band" style="padding-top:8px">
  <div
    class="cw"
    role="presentation"
    bind:clientWidth={wrapW}
    onpointermove={move}
    onpointerdown={move}
    onpointerleave={(e) => {
      if (e.pointerType === 'mouse') cur = null;
    }}
  >
    <div class="fig prof" bind:clientWidth={pw} bind:clientHeight={ph}>
      <svg role="img" aria-label="Route profile">
        {#if prof}
          {#each prof.areas as a}<path d={a.d} fill={a.c} stroke={a.c} stroke-width=".6" />{/each}
          <path d={prof.line} fill="none" stroke="var(--ink)" stroke-width="1.6" />
          {#each prof.ticks as v}
            <line x1={prof.x(v)} x2={prof.x(v)} y1={prof.base} y2={prof.base + 4} stroke="var(--mut)" />
            <text x={prof.x(v)} y={prof.H - 6} font-size="12" text-anchor="middle" fill="var(--mut)">{v / 1000}</text>
          {/each}
          <text x={PL} y={prof.H - 6} font-size="12" text-anchor="end" dx="-6" fill="var(--mut)">km</text>
          {#each [prof.lo, prof.lo + prof.span] as a}
            <text x={PL - 6} y={prof.Y(a) + 4} font-size="12" text-anchor="end" fill="var(--mut)">{Math.round(a)}</text>
          {/each}
          {#each prof.bands as b}
            <rect x={b.x} y={prof.pad.t - 6} width={b.w} height={prof.base - prof.pad.t + 6} fill={b.fill} opacity={b.op} />
          {/each}
          {#if prof.posX != null}
            <line
              x1={prof.posX}
              x2={prof.posX}
              y1={prof.pad.t + 36}
              y2={prof.base}
              stroke="var(--b)"
              stroke-width="1.5"
              stroke-dasharray="4 3"
            />
            <text x={prof.posX - 4} y={prof.pad.t + 32} font-size="12" font-weight="600" text-anchor="end" fill="var(--b)">position</text>
          {/if}
          {#if prof.spX != null}
            {@const sx = prof.spX}
            <line x1={sx} x2={sx} y1={prof.pad.t - 4} y2={prof.base} stroke="var(--ink)" stroke-width="2" />
            <path d="M{sx} {prof.pad.t - 4}h-18l5 6-5 6h18z" fill="var(--ink)" />
            <text x={sx - 22} y={prof.pad.t + 7} font-size="12" font-weight="700" text-anchor="end" fill="var(--ink)">
              sprint {out.sprint.m} m
            </text>
          {/if}
          {#each prof.climbs as c}
            <circle cx={c.cx} cy={c.cy} r="11" fill={c.col} />
            <text x={c.cx} y={c.cy + 4.5} font-size="13" font-weight="700" text-anchor="middle" fill="var(--bg)">{c.n}</text>
          {/each}
        {/if}
      </svg>
    </div>
    <div class="fig" style="height:40px;margin-top:6px" bind:clientWidth={tw} bind:clientHeight={th}>
      <svg role="img" aria-label="Tactics along the race">
        {#each strip as o}
          <rect x={o.x0} y="4" width={o.w} height={th - 8} rx="3" fill={o.c} opacity={o.op} />
          {#if o.lbl}<text x={o.x0 + o.w / 2} y={th / 2 + 4} font-size="12" font-weight="600" text-anchor="middle" fill={o.ink}>
              {o.lbl}
            </text>{/if}
        {/each}
      </svg>
    </div>
    <div class="fig wbal" bind:clientWidth={ww} bind:clientHeight={wh}>
      <svg role="img" aria-label="W′ balance along the race">
        {#if wb}
          <rect x={PL} y={wb.Y(0)} width={wb.W - PL - PR} height={Math.max(0, wb.Y(wb.mn) - wb.Y(0))} fill="var(--r)" opacity=".15" />
          <line x1={PL} x2={wb.W - PR} y1={wb.Y(0)} y2={wb.Y(0)} stroke="var(--mut)" stroke-dasharray="3 3" />
          <polyline points={wb.pts} fill="none" stroke="var(--b)" stroke-width="2" />
          <text x={PL - 6} y={wb.Y(W0) + 10} font-size="12" text-anchor="end" fill="var(--mut)">W′</text>
          <text x={PL - 6} y={wb.Y(0) + 4} font-size="12" text-anchor="end" fill="var(--mut)">0</text>
          <circle cx={wb.mx} cy={wb.my} r="4" fill={S.minW < 0 ? 'var(--r)' : 'var(--b)'} />
        {/if}
      </svg>
    </div>
    {#if tip && cur != null}
      <div class="cur" style="left:{cur}px"></div>
      <div class="tip" style="left:{tipLeft}px" bind:clientWidth={tipW}>
        <b>{fmtKm(tip.x)} km</b> · {Math.round(tip.alt)} m<br />
        Grade {dec(tip.g * 100)}% · {Math.round(tip.tr.v * 3.6)} km/h<br />
        Needed ~{Math.round(tip.tr.p)} W · W′ {Math.round((Math.max(0, tip.tr.w) / W0) * 100)}%<br />
        Time {fmtT(tip.tr.t)}<br />
        <i style="background:{TT[tip.z.type].c}"></i>{TT[tip.z.type].l}
      </div>
    {/if}
  </div>
  <div class="legend">
    <span><i style="background:var(--g)"></i>under 2%</span><span><i style="background:var(--y)"></i>2–5%</span>
    <span><i style="background:var(--o)"></i>5–8%</span><span><i style="background:var(--r)"></i>over 8%</span>
    <span><i style="background:var(--b)"></i>your W′ balance (anaerobic “matches”)</span>
    <span><i style="background:var(--r);opacity:.4"></i>your weak duration, 3–20 min</span>
  </div>
</section>

<style>
  .prof {
    min-height: 300px;
    height: clamp(300px, 42vw, 440px);
  }
  .wbal {
    height: 120px;
    margin-top: 4px;
  }
  .cw {
    position: relative;
    touch-action: pan-y;
    cursor: crosshair;
  }
  .cur {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 0;
    border-left: 1.5px solid var(--ink);
    pointer-events: none;
  }
  .tip {
    position: absolute;
    top: 6px;
    pointer-events: none;
    background: var(--bg);
    color: var(--ink);
    border: 1px solid var(--line);
    box-shadow: 0 4px 16px rgb(0 0 0 / 0.15);
    border-radius: 10px;
    padding: 8px 10px;
    font-size: 13px;
    line-height: 1.4;
    white-space: nowrap;
    z-index: 2;
  }
  .tip b {
    font-family: 'Barlow Condensed', Barlow, sans-serif;
    font-size: 18px;
  }
  .tip i {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 2px;
    margin-right: 6px;
    vertical-align: 0;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    font-size: 13px;
    color: var(--mut);
    margin-top: 8px;
  }
  .legend i {
    display: inline-block;
    width: 12px;
    height: 12px;
    border-radius: 2px;
    vertical-align: -1px;
    margin-right: 5px;
  }
</style>
