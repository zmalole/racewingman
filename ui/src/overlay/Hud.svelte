<script lang="ts">
  import { onMount } from 'svelte';
  import {
    getPlan,
    onPlanChanged,
    openPlanner,
    closeOverlay,
    quitApp,
    onRace,
    onZoom,
    overlayZoom,
    overlayZoomGet,
    raceCmd,
    raceGet,
    type ZoomDir,
  } from '../shared/api';
  import { dec, fmtDist, fmtKm, gradeColor } from '../shared/format';
  import type { CoachMode, Plan, RaceCmd, RaceView, TestMode } from '../shared/types';
  import { topNeed } from './need';

  let plan = $state<Plan | null>(null);
  let race = $state<RaceView>({
    x: 0,
    run: false,
    k: 1,
    wFrac: 1,
    wLive: false,
    msg: '',
    screen: '',
    locked: false,
    app: null,
    power: null,
    coach: {
      mode: 'none',
      target: null,
      unit: '',
      text: '',
      cadence: null,
      needNow: null,
      groupPos: '',
      groupUnit: '',
      place: null,
      advice: null,
      gap: null,
      closing: null,
      test: false,
      testPower: null,
    },
  });
  let menu = $state(false);
  let zoom = $state(1);
  const setZoom = (d: ZoomDir) =>
    overlayZoom(d)
      .then((z) => (zoom = z))
      .catch(() => {});

  // Mode panel title and colours (window tint, panel).
  const MODES: Record<Exclude<CoachMode, 'none'>, { t: string; bg: string; panel: string }> = {
    sprint: { t: 'SPRINT', bg: '#0b3d1f', panel: '#15803d' },
    mine: { t: 'MY ATTACK', bg: '#2e1065', panel: '#6d28d9' },
    attack: { t: 'RIVAL’S ATTACK', bg: '#4a0d0d', panel: '#b91c1c' },
    bridge: { t: 'BRIDGE', bg: '#0c2d5c', panel: '#1d4ed8' },
  };
  const TESTS: [TestMode | null, string][] = [
    ['sprint', 'Sprint'],
    ['mine', 'My attack'],
    ['attack', 'Rival’s attack'],
    ['bridge', 'Bridge'],
    ['position', 'Position advice'],
    [null, 'Stop test'],
  ];
  const c = $derived(race.coach);
  const mode = $derived(c.mode === 'none' ? null : MODES[c.mode]);
  const power = $derived(c.testPower ?? race.power);
  function test(m: TestMode | null) {
    menu = false;
    send({ cmd: 'test', mode: m });
  }
  let here = $state('');

  onMount(() => {
    getPlan()
      .then((p) => (plan = p))
      .catch(() => {});
    raceGet()
      .then((r) => (race = r))
      .catch(() => {});
    overlayZoomGet()
      .then((z) => (zoom = z))
      .catch(() => {});
    const un = [onPlanChanged((p) => (plan = p)), onRace((r) => (race = r)), onZoom((z) => (zoom = z))];
    return () => un.forEach((u) => u.then((f) => f()));
  });

  const send = (c: RaceCmd) =>
    raceCmd(c)
      .then((r) => (race = r))
      .catch(() => {});

  function setHere() {
    const v = parseFloat(here.replace(',', '.'));
    if (isFinite(v)) send({ cmd: 'set', m: v * 1000 });
    here = '';
  }

  // Same keys as the global hotkeys, without ⌥⇧, while this window has focus.
  function onKey(e: KeyboardEvent) {
    // Zoom like the Swift app: ⇧ or ⌘ with + / − (also the keypad) while the overlay has focus.
    if ((e.shiftKey || e.metaKey) && !e.altKey) {
      const z: ZoomDir | null =
        ['=', '+'].includes(e.key) || e.code === 'NumpadAdd'
          ? 'in'
          : ['-', '_', '−'].includes(e.key) || e.code === 'NumpadSubtract'
            ? 'out'
            : null;
      if (z) {
        e.preventDefault();
        setZoom(z);
        return;
      }
    }
    if ((e.target as HTMLElement).tagName === 'INPUT' || e.altKey || e.metaKey) return;
    const c: RaceCmd | null =
      e.code === 'Space'
        ? { cmd: 'toggle' }
        : e.key === 'ArrowRight'
          ? { cmd: 'nudge', m: 100 }
          : e.key === 'ArrowLeft'
            ? { cmd: 'nudge', m: -100 }
            : e.key === 'ArrowUp'
              ? { cmd: 'nudge', m: 1000 }
              : e.key === 'ArrowDown'
                ? { cmd: 'nudge', m: -1000 }
                : null;
    if (c) {
      e.preventDefault();
      send(c);
    }
  }

  // ---- where we are ----
  const idx = $derived(plan ? Math.min(plan.need.length - 1, Math.max(0, Math.floor(race.x / plan.step))) : 0);
  const now = $derived.by(() => {
    if (!plan || !plan.tactics.length) return null;
    const T = plan.tactics,
      x = race.x;
    let zi = T.findIndex((o) => x >= o.x0 && x < o.x1);
    if (zi < 0) zi = x >= plan.total - 1 ? T.length - 1 : 0;
    return { z: T[zi], next: T[zi + 1] ?? null };
  });
  const nd = $derived(topNeed(now?.z ?? null, race.coach.needNow, plan?.need[idx] ?? 0));

  // ---- whole-race bar ----
  let bw = $state(0),
    bh = $state(0);

  // ---- profile: 600 m behind, 4 km ahead ----
  let pw = $state(0),
    ph = $state(0);
  const prof = $derived.by(() => {
    if (!plan || !pw || !ph) return null;
    const p = plan,
      W = pw,
      H = ph,
      x = race.x,
      step = p.step;
    const span = Math.min(4600, p.total),
      b1 = Math.min(p.total, Math.max(0, x - 600) + span),
      b0 = Math.max(0, b1 - span);
    const segs = p.grade.map((g, i) => ({ x: i * step, len: step, alt: p.alt[i], g })).filter((q) => q.x + q.len > b0 && q.x < b1);
    if (!segs.length) return null;
    const alts = segs.map((q) => q.alt),
      lo = Math.min(...alts),
      sp = Math.max(Math.max(...alts) - lo, 25);
    const pad = { l: 2, r: 2, t: 22, b: 30 },
      base = H - pad.b;
    const X = (v: number) => pad.l + ((v - b0) / (b1 - b0)) * (W - pad.l - pad.r);
    const Y = (a: number) => pad.t + (1 - (a - lo) / sp) * (base - pad.t);
    const s = segs.find((q) => x >= q.x && x < q.x + q.len) ?? segs[segs.length - 1];
    const ticks: number[] = [];
    for (let k = Math.ceil(b0 / 1000) * 1000; k <= b1; k += 1000) ticks.push(k);
    return {
      W,
      H,
      pad,
      base,
      X,
      ticks,
      areas: segs.map((q) => ({
        d: `M${X(q.x)} ${base}L${X(q.x)} ${Y(q.alt)}L${X(q.x + q.len)} ${Y(q.alt + q.g * q.len)}L${X(q.x + q.len)} ${base}Z`,
        c: gradeColor(q.g),
      })),
      line: segs.map((q, j) => (j ? 'L' : 'M') + X(q.x) + ' ' + Y(q.alt)).join(''),
      zones: p.tactics
        .filter((o) => o.x1 > b0 && o.x0 < b1)
        .map((o) => ({
          x: X(Math.max(o.x0, b0)),
          w: Math.max(1, X(Math.min(o.x1, b1)) - X(Math.max(o.x0, b0))),
          c: o.color,
          op: o.type === 'wheel' ? 0.5 : 1,
        })),
      climbs: p.climbs
        .map((c) => ({ cx: X(c.x), n: c.n, c: c.risk === 'high' ? 'var(--r)' : 'var(--ink)' }))
        .filter((c) => c.cx >= 0 && c.cx <= W),
      mx: X(x),
      my: Y(s.alt + s.g * (x - s.x)),
    };
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="hud" style={mode ? `background:${mode.bg}f2` : ''}>
  <!-- Window header: the only drag area. "deep" makes everything inside drag (incl. the SVG grip); buttons still click. -->
  <header class="head" data-tauri-drag-region="deep">
    <svg class="grip" viewBox="0 0 8 12" aria-hidden="true">
      {#each [2, 6, 10] as y}<circle cx="2" cy={y} r="1.1" /><circle cx="6" cy={y} r="1.1" />{/each}
    </svg>
    <span class="ttl">RaceWingman</span>
    <span class="src" class:on={race.locked}>{race.locked ? `● ${race.app}` : '○ Estimating'}</span>
    <span class="sp"></span>
    <button onclick={() => setZoom('out')} aria-label="Smaller (⌥⇧−)" title="Smaller (⌥⇧−)">−</button>
    <button class="zl" onclick={() => setZoom('reset')} aria-label="Reset zoom (⌥⇧0)" title="Reset zoom (⌥⇧0)">
      {Math.round(zoom * 100)}%
    </button>
    <button onclick={() => setZoom('in')} aria-label="Bigger (⌥⇧=)" title="Bigger (⌥⇧=)">+</button>
    <button class="x" onclick={() => closeOverlay().catch(() => {})} aria-label="Close overlay (⌥⇧O)" title="Close overlay (⌥⇧O)">×</button>
  </header>
  {#if plan && now}
    <div class="top">
      <div><span class="num">{fmtKm(race.x)}</span><span class="u">/ {fmtKm(plan.total)} km</span></div>
      {#if c.needNow != null || power != null || nd.src === 'start plan'}
        <div>
          <span class="num" style={power != null && power > nd.w * 1.15 && power > (plan.cp ?? Infinity) ? 'color:var(--o)' : ''}>
            {Math.round(nd.w)}
          </span><span class="u">W need · {nd.src}{power != null ? ` · you ${power}` : ''}</span>
        </div>
      {:else}
        <div><span class="num">{Math.round(plan.need[idx])}</span><span class="u">W planned</span></div>
      {/if}
      <div>
        <span class="num" style="color:{race.wFrac < 0.25 ? 'var(--r)' : 'var(--b)'}">{Math.round(race.wFrac * 100)}%</span><span class="u">
          W′ {race.wLive ? 'now' : 'by plan'}
        </span>
      </div>
      <div><span class="num">{dec(plan.grade[idx] * 100)}%</span><span class="u">grade</span></div>
      {#if c.groupPos}
        <div class="grp">
          <span class="num">{c.groupPos}</span><span class="u">
            {c.groupUnit}{c.place ? ` · ${c.place[0]}/${c.place[1]}` : ''}
          </span>{#if c.advice}<span class="tgt" title={c.advice.text}>→ {c.advice.target}</span>{/if}
        </div>
      {:else if c.place}
        <div><span class="num">{c.place[0]}</span><span class="u">of {c.place[1]} in race</span></div>
      {/if}
    </div>

    <div class="bar" bind:clientWidth={bw} bind:clientHeight={bh}>
      <svg aria-hidden="true">
        {#if bw}
          {#each plan.tactics as o}
            <rect
              x={(o.x0 / plan.total) * bw}
              y="0"
              width={Math.max(1, ((o.x1 - o.x0) / plan.total) * bw)}
              height={bh}
              fill={o.color}
              opacity={o.type === 'wheel' ? 0.5 : 1}
            />
          {/each}
          {@const mx = (race.x / plan.total) * bw}
          <rect x="0" y="0" width={mx} height={bh} fill="var(--bg)" opacity=".6" />
          <rect x={mx - 2} y="0" width="4" height={bh} fill="var(--ink)" />
        {/if}
      </svg>
    </div>

    {#if mode}
      {@const low = power != null && c.target != null && power < c.target * 0.92}
      <div class="mode" style="background:{mode.panel}">
        <div class="mt">{mode.t}{c.test ? ' · TEST' : ''}</div>
        <div class="mnums">
          <div><b>{power ?? '—'}</b><span>{low ? 'W now ↑' : 'W now'}</span></div>
          <div><b>{c.target != null ? Math.round(c.target) : '—'}</b><span>{c.unit}</span></div>
          {#if c.mode === 'bridge'}
            <div>
              <b>{c.gap != null ? Math.round(c.gap) : '—'}</b><span>
                m to group{c.closing != null ? ` · ${c.closing >= 0 ? 'closing' : 'opening'} ${dec(Math.abs(c.closing))} m/s` : ''}
              </span>
            </div>
          {:else}
            <div><b>{c.cadence ?? '—'}</b><span>cadence</span></div>
          {/if}
        </div>
        <div class="mtxt">{c.text}</div>
      </div>
    {:else}
      <div class="prof" bind:clientWidth={pw} bind:clientHeight={ph}>
        <svg role="img" aria-label="Profile ahead">
          {#if prof}
            {#each prof.areas as a}<path d={a.d} fill={a.c} stroke={a.c} stroke-width=".6" />{/each}
            <path d={prof.line} fill="none" stroke="var(--ink)" stroke-width="1.5" />
            {#each prof.zones as z}<rect x={z.x} y={prof.base + 3} width={z.w} height="8" fill={z.c} opacity={z.op} />{/each}
            {#each prof.ticks as k}<text x={prof.X(k)} y={prof.H - 4} font-size="12" text-anchor="middle" fill="var(--mut)">
                {k / 1000}
              </text>{/each}
            {#each prof.climbs as c}
              <circle cx={c.cx} cy="11" r="10" fill={c.c} />
              <text x={c.cx} y="15" font-size="12" font-weight="700" text-anchor="middle" fill="var(--bg)">{c.n}</text>
            {/each}
            <rect
              x={prof.pad.l}
              y={prof.pad.t - 4}
              width={Math.max(0, prof.mx - prof.pad.l)}
              height={prof.base - prof.pad.t + 4}
              fill="var(--bg)"
              opacity=".45"
            />
            <line x1={prof.mx} x2={prof.mx} y1={prof.pad.t - 4} y2={prof.base} stroke="var(--ink)" stroke-width="2" />
            <circle cx={prof.mx} cy={prof.my} r="6" fill="var(--b)" stroke="var(--bg)" stroke-width="2" />
          {/if}
        </svg>
      </div>

      <div class="now" style="--c:{now.z.color}">
        <div class="lbl">{now.z.label}<span>{fmtDist(now.z.x1 - race.x)} left</span></div>
        <div class="txt">{now.z.txt}</div>
      </div>
      {#if now.next}
        <div class="next" style="--c:{now.next.color}">
          <span class="mut">In <b>{fmtDist(now.next.x0 - race.x)}</b>:</span> <b><i></i>{now.next.label}</b><span class="t">
            {' — '}{now.next.txt}
          </span>
        </div>
      {/if}
    {/if}

    <div class="ctl">
      <button class="go" onclick={() => send({ cmd: 'toggle' })}>{race.run ? 'Pause' : 'Start'}</button>
      <button onclick={() => send({ cmd: 'nudge', m: -100 })} aria-label="Back 100 metres">−100 m</button>
      <button onclick={() => send({ cmd: 'nudge', m: 100 })} aria-label="Forward 100 metres">+100 m</button>
      <input
        type="text"
        inputmode="decimal"
        placeholder="km"
        aria-label="I am now at km"
        bind:value={here}
        onkeydown={(e) => {
          if (e.key === 'Enter') setHere();
        }}
      />
      <button onclick={setHere}>I’m here</button>
      <button onclick={() => send({ cmd: 'zero' })}>Back to start</button>
    </div>
    <div class="stat">
      <!-- Position advice goes here, not in a block above the profile, so nothing jumps when it comes and goes. -->
      <div class="mut small" class:advtxt={!!c.advice} role="status">
        {c.advice?.text || race.msg || race.screen}
      </div>
      <button class="more" onclick={() => (menu = !menu)} aria-label="Menu" aria-expanded={menu}>…</button>
      {#if menu}
        <div class="pop" role="menu">
          <button
            role="menuitem"
            onclick={() => {
              menu = false;
              openPlanner().catch(() => {});
            }}
          >
            Open planner
          </button>
          <button
            role="menuitem"
            onclick={() => {
              menu = false;
              closeOverlay().catch(() => {});
            }}
          >
            Close overlay
          </button>
          <div class="mut small sep">Test modes</div>
          {#each TESTS as [m, l]}<button role="menuitem" onclick={() => test(m)}>{l}</button>{/each}
          <button role="menuitem" class="quit" onclick={() => quitApp().catch(() => {})}>Quit RaceWingman</button>
          <div class="mut small keys">
            Keys, also in your cycling app: ⌥⇧Space start/pause · ⌥⇧←/→ ±100 m · ⌥⇧↑/↓ ±1 km · ⌥⇧=/− zoom, ⌥⇧0 reset · ⌥⇧O show/hide overlay
          </div>
        </div>
      {/if}
    </div>
  {:else}
    <div class="top"><div class="num">No plan loaded</div></div>
    <p class="mut">Open the planner to send a plan.</p>
  {/if}
</div>

<style>
  /* Plan colours are made for a dark background, so the overlay is always dark. */
  :global(:root) {
    color-scheme: dark;
  }
  :global(html),
  :global(body) {
    background: transparent;
    overflow: hidden;
  }
  :global(body) {
    border-radius: 12px;
  }
  .hud {
    height: 100vh;
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 8px 10px;
    border-radius: 12px;
    background: rgb(15 18 20 / 0.95);
    color: var(--ink);
    overflow: clip;
  }
  .top {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 18px;
    align-items: baseline;
    flex: none;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
    height: 26px;
    margin: -8px -10px 2px;
    padding: 0 6px 0 10px;
    background: rgb(255 255 255 / 0.06);
    border-bottom: 1px solid var(--line);
    border-radius: 12px 12px 0 0;
    font-size: 12px;
    color: var(--mut);
    cursor: grab;
    user-select: none;
    -webkit-user-select: none;
  }
  .head:active {
    cursor: grabbing;
  }
  .grip {
    width: 8px;
    height: 12px;
    fill: var(--mut);
    flex: none;
    pointer-events: none;
  }
  .ttl {
    font-weight: 600;
    color: var(--ink);
  }
  .sp {
    flex: 1;
    align-self: stretch;
  }
  .head button {
    min-width: 22px;
    height: 20px;
    padding: 0 5px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: rgb(0 0 0 / 0.25);
    color: var(--ink);
    cursor: pointer;
    font-size: 12px;
    line-height: 1;
  }
  .head button:hover {
    background: rgb(255 255 255 / 0.12);
  }
  .head .zl {
    min-width: 40px;
    color: var(--mut);
  }
  .head .x {
    margin-left: 4px;
    font-size: 14px;
  }
  .head .x:hover {
    background: var(--r);
    border-color: var(--r);
  }
  .top .num {
    font-size: 30px;
  }
  .u {
    font-size: 14px;
    color: var(--mut);
    margin-left: 4px;
  }
  .bar {
    height: 12px;
    flex: none;
    border-radius: 3px;
    overflow: hidden;
  }
  .bar svg,
  .prof svg {
    display: block;
    width: 100%;
    height: 100%;
  }
  .prof {
    position: relative;
    flex: 1 1 100px;
    min-height: 56px;
  }
  .prof svg {
    position: absolute;
    inset: 0;
  }
  .now {
    background: var(--card);
    border-radius: 12px;
    padding: 8px 12px;
    border-left: 8px solid var(--c);
    flex: none;
  }
  .lbl {
    font-family: 'Barlow Condensed', Barlow, sans-serif;
    font-weight: 700;
    font-size: 22px;
    line-height: 1.1;
  }
  .lbl span {
    font-size: 0.7em;
    color: var(--mut);
    margin-left: 8px;
  }
  .txt {
    font-size: 15px;
    line-height: 1.35;
  }
  .next {
    font-size: 13px;
    line-height: 1.35;
    flex: none;
  }
  .next b i {
    display: inline-block;
    width: 11px;
    height: 11px;
    border-radius: 3px;
    background: var(--c);
    margin: 0 5px 0 3px;
  }
  .ctl {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    flex: none;
  }
  .ctl button,
  .ctl input {
    min-height: 32px;
    padding: 3px 9px;
    border-radius: 10px;
    border: 1.5px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    cursor: pointer;
    font-size: 13px;
  }
  .ctl input {
    width: 5em;
    cursor: text;
  }
  .ctl button:focus-visible,
  .ctl input:focus {
    outline: 3px solid var(--b);
    outline-offset: 1px;
  }
  .go {
    background: var(--ink) !important;
    color: var(--bg) !important;
    border-color: var(--ink) !important;
    font-weight: 700;
    min-width: 5em;
  }
  .small {
    font-size: 12px;
  }
  .small:empty {
    display: none;
  }
  .src {
    font-weight: 600;
    margin-right: 6px;
  }
  .src.on {
    color: #22c55e;
  }
  .top .num + .u {
    white-space: nowrap;
  }
  .mode {
    flex: 1 1 auto;
    border-radius: 10px;
    padding: 8px 12px;
    color: #fff;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-height: 0;
    overflow: hidden;
  }
  .mt {
    font-family: 'Barlow Condensed', Barlow, sans-serif;
    font-weight: 700;
    font-size: 26px;
    letter-spacing: 2px;
    line-height: 1;
  }
  .mnums {
    display: flex;
    gap: 22px;
    align-items: flex-end;
  }
  .mnums div {
    display: flex;
    flex-direction: column;
  }
  .mnums b {
    font-family: 'Barlow Condensed', Barlow, sans-serif;
    font-size: 52px;
    line-height: 0.95;
    font-variant-numeric: tabular-nums;
  }
  .mnums span {
    font-size: 12px;
    font-weight: 600;
    opacity: 0.85;
  }
  .mtxt {
    font-size: 15px;
    font-weight: 600;
    line-height: 1.3;
  }
  .grp {
    white-space: nowrap;
  }
  .tgt {
    font-size: 12px;
    font-weight: 700;
    background: var(--y);
    color: #121417;
    border-radius: 4px;
    padding: 0 5px;
    margin-left: 6px;
    vertical-align: 2px;
  }
  .advtxt {
    color: var(--y);
    font-weight: 600;
  }
  .stat {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    flex: none;
  }
  .stat > div {
    flex: 1;
  }
  .more {
    flex: none;
    padding: 0 9px;
    min-height: 22px;
    border-radius: 8px;
    border: 1.5px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    cursor: pointer;
    font-size: 13px;
  }
  /* Two columns so the whole menu fits the window; scrolls only if the window was made very short. */
  .pop {
    position: fixed;
    right: 10px;
    bottom: 34px;
    z-index: 5;
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-content: start;
    gap: 4px;
    padding: 8px;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 10px;
    width: min(380px, calc(100vw - 20px));
    max-height: calc(100vh - 44px);
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .pop .sep,
  .pop .keys,
  .pop .quit {
    grid-column: 1 / -1;
  }
  .keys {
    margin-top: 4px;
    line-height: 1.35;
  }
  .sep {
    margin-top: 4px;
  }
  .pop .quit {
    margin-top: 4px;
    color: var(--r);
  }
  .pop button {
    text-align: left;
    min-height: 28px;
    padding: 3px 9px;
    border-radius: 8px;
    border: 1.5px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    cursor: pointer;
    font-size: 13px;
  }
  @media (max-height: 420px) {
    .next .t {
      display: none;
    }
  }
</style>
