<script lang="ts">
  import { onMount } from 'svelte';
  import { defaultInputs, onProfile, onRouteSelected, profileGet, routeSelected, routesAdopt, setPlan, simulate } from '../shared/api';
  import type { PlannerInputs, PlannerOutput, ProfileView, SelectedRoute } from '../shared/types';
  import Header from './Header.svelte';
  import Profile from './Profile.svelte';
  import Kpis from './Kpis.svelte';
  import PlanTable from './PlanTable.svelte';
  import Climbs from './Climbs.svelte';
  import Attacks from './Attacks.svelte';
  import Sprint from './Sprint.svelte';
  import Settings from './Settings.svelte';
  import PowerCurve from './PowerCurve.svelte';
  import type { St } from './state';
  import { migrate, type Saved } from './migrate';

  const KEY = 'raceplan4'; // bumped: older saves hold Russian source labels

  let st = $state<St | null>(null);
  let out = $state<PlannerOutput | null>(null);
  let err = $state('');
  /** Rides in the cyclist profile (the power curve comes from them). */
  let rides = $state(0);

  /** Library id of the planned route; attacks are per route, so they reset when it changes. */
  let routeId: string | null = null;

  /** Settings defaults, with the power curve and weight from the cyclist profile and the selected route. */
  async function defaults(p: ProfileView, r: SelectedRoute | null): Promise<St> {
    const d = await defaultInputs();
    return { ...d, mmp: p.mmp, mass: p.weight ?? d.mass, routeSrc: r?.name ?? '', routeAlt: r?.alt ?? [] };
  }

  function useRoute(s: St, r: SelectedRoute | null) {
    if ((r?.id ?? null) !== routeId) s.attacks = [];
    routeId = r?.id ?? null;
    s.routeSrc = r?.name ?? '';
    s.routeAlt = r?.alt ?? [];
  }

  onMount(() => {
    const stops: (() => void)[] = [];
    let gone = false;
    (async () => {
      const [p, sel] = await Promise.all([profileGet(), routeSelected()]);
      rides = p.rides.length;
      let saved: St | null = null;
      try {
        const raw = JSON.parse(localStorage.getItem(KEY) || 'null') as Saved | null;
        if (raw) saved = migrate(raw, p.mmp, p.rides.length > 0);
      } catch {}
      if (saved) {
        // The route comes from the library; a route saved before the library existed is added to it.
        const r = sel ?? (saved.routeAlt?.length ? await routesAdopt(saved.routeSrc || 'Route', saved.routeAlt).catch(() => null) : null);
        // Same route as last time: keep its attacks.
        routeId = r && saved.routeAlt?.length === r.alt.length ? r.id : null;
        useRoute(saved, r);
      } else routeId = sel?.id ?? null;
      st = saved ?? (await defaults(p, sel));
      stops.push(
        await onRouteSelected((r) => {
          if (st) useRoute(st, r);
        }),
      );
      stops.push(
        await onProfile((v) => {
          rides = v.rides.length;
          if (!st) return;
          // The profile changed: refit CP/W′ from the new curve (Rust fills them if there is too little data).
          st.mmp = v.mmp;
          st.cp = v.cp ? Math.round(v.cp.cp) : null;
          st.wp = v.cp ? Math.round(v.cp.wp / 500) / 2 : null;
          if (v.weight) st.mass = v.weight;
        }),
      );
      if (gone) stops.forEach((f) => f());
    })();
    return () => {
      gone = true;
      stops.forEach((f) => f());
    };
  });

  async function reset() {
    try {
      localStorage.removeItem(KEY);
    } catch {}
    const [p, r] = await Promise.all([profileGet(), routeSelected()]);
    st = await defaults(p, r);
  }

  /** What actually goes to Rust: empty or out-of-range fields fall back like in the artifact. */
  function clean(s: St): PlannerInputs {
    const n = (v: unknown, d: number) => (typeof v === 'number' && isFinite(v) && v > 0 ? v : d);
    return {
      ...s,
      pack: n(s.pack, 3.4),
      laps: Math.max(1, Math.round(n(s.laps, 1))),
      mass: n(s.mass, 68),
      bike: n(s.bike, 8),
      cp: typeof s.cp === 'number' && s.cp > 0 ? s.cp : null,
      wp: typeof s.wp === 'number' && s.wp > 0 ? s.wp : null,
      startD: Math.max(0, Math.min(300, Math.round(Number(s.startD) || 0))),
      attacks: s.attacks.map((a) => ({ km: Math.max(0, Number(a.km) || 0), d: Number(a.d) || 20 })),
    };
  }

  // Recompute (debounced) on any change, then hand the plan to the overlay and persist.
  let seq = 0;
  $effect(() => {
    if (!st) return;
    const snap = $state.snapshot(st) as St;
    const my = ++seq;
    if (!snap.routeAlt.length) {
      // No route yet: nothing to plan; keep the settings.
      out = null;
      try {
        localStorage.setItem(KEY, JSON.stringify(snap));
      } catch {}
      return;
    }
    const h = setTimeout(async () => {
      try {
        const o = await simulate(clean(snap));
        if (my !== seq || !st) return;
        out = o;
        err = '';
        if (st.cp == null) st.cp = o.cp;
        if (st.wp == null) st.wp = o.wp;
        try {
          localStorage.setItem(KEY, JSON.stringify(snap));
        } catch {}
        await setPlan(o.plan);
      } catch (e) {
        if (my === seq) err = String(e);
      }
    }, 150);
    return () => clearTimeout(h);
  });
</script>

{#if st}
  <Header bind:st {out} {err} {rides} />
  {#if !st.routeAlt.length}
    <section class="band">
      <h2>Pick a route to plan the race</h2>
      <p class="mut">
        Open “Routes” above, add a GPX of the course or a FIT of a ride on it, and pick “Plan this route”.
        {#if !rides}Then add your rides in “Cyclist profile”, so the plan knows your power curve.{/if}
      </p>
    </section>
  {/if}
  {#if out}
    <Profile {out} />
    <Kpis {out} pack={st.pack} />
    <PlanTable {out} />
    <Climbs {out} mass={st.mass} />
    <Attacks bind:st {out} />
    <Sprint {out} />
  {/if}
  <Settings bind:st onreset={reset} />
  {#if out}
    <PowerCurve mmp={st.mmp} cp={out.cp} wp={out.wp} />
  {/if}
{/if}
