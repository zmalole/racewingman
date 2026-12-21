<script lang="ts">
  import { onMount } from 'svelte';
  import { onProfile, profileAdd, profileClear, profileGet, profileRemove } from '../shared/api';
  import { fmtT } from '../shared/format';
  import type { ProfileView, Ride } from '../shared/types';
  import PowerCurve from '../planner/PowerCurve.svelte';

  let p = $state<ProfileView | null>(null);
  /** Result of the last add/remove; stays until the next one. */
  let note = $state('');
  let err = $state('');
  let busy = $state(false);
  /** “Remove all” was clicked once: a second click within 4 s removes every ride. */
  let armed = $state(false);
  let armTimer: ReturnType<typeof setTimeout> | undefined;

  /** Durations shown per ride, s. */
  const COLS: [number, string][] = [
    [5, '5 s'],
    [60, '1 min'],
    [300, '5 min'],
    [1200, '20 min'],
  ];

  onMount(() => {
    let stop: (() => void) | undefined,
      gone = false;
    profileGet()
      .then((v) => (p = v))
      .catch((x) => (err = String(x)));
    onProfile((v) => (p = v)).then((un) => (gone ? un() : (stop = un)));
    return () => {
      gone = true;
      stop?.();
      clearTimeout(armTimer);
    };
  });

  const bytes = async (f: File) => Array.from(new Uint8Array(await f.arrayBuffer()));
  const plural = (n: number, w: string) => `${n} ${w}${n === 1 ? '' : 's'}`;

  async function onAdd(e: Event) {
    const inp = e.currentTarget as HTMLInputElement,
      files = [...(inp.files ?? [])];
    if (!files.length) return;
    busy = true;
    note = '';
    err = '';
    try {
      const r = await profileAdd(await Promise.all(files.map(async (f) => [f.name, await bytes(f)] as [string, number[]])));
      p = r.view;
      const parts = [`Added ${plural(r.added, 'ride')}`];
      if (r.dup.length) parts.push(`already in the profile: ${r.dup.join(', ')}`);
      note = parts.join('; ') + '.';
      if (r.failed.length) err = `No power data or not a FIT file: ${r.failed.join(', ')}`;
    } catch (x) {
      err = String(x);
    }
    busy = false;
    inp.value = '';
  }

  async function remove(r: Ride) {
    err = '';
    try {
      p = await profileRemove(r.id);
      note = `Removed ${r.name}.`;
    } catch (x) {
      err = String(x);
    }
  }

  async function removeAll() {
    if (!armed) {
      armed = true;
      clearTimeout(armTimer);
      armTimer = setTimeout(() => (armed = false), 4000);
      return;
    }
    armed = false;
    err = '';
    try {
      p = await profileClear();
      note = 'Removed all rides.';
    } catch (x) {
      err = String(x);
    }
  }

  const day = (t: number | null) =>
    t == null ? '—' : new Date(t * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
  /** This ride sets the profile best at `d` s. */
  const top = (r: Ride, d: number) => p != null && r.mmp[d] != null && p.mmp[d] != null && r.mmp[d] >= p.mmp[d] - 0.5;
</script>

<header class="band top">
  <div>
    <h1>Cyclist profile</h1>
    {#if p}
      <div class="src">
        <span><b>{plural(p.rides.length, 'ride')}</b></span>
        {#if p.cp}<span>CP <b>{Math.round(p.cp.cp)} W</b></span><span>W′ <b>{(p.cp.wp / 1000).toFixed(1)} kJ</b></span>{/if}
        {#if p.weight}<span>Weight <b>{p.weight} kg</b></span>{/if}
      </div>
    {/if}
  </div>
  <label class="fbtn pri" aria-busy={busy}>
    {busy ? 'Reading…' : 'Add rides: FIT'}<input type="file" accept=".fit" multiple disabled={busy} onchange={onAdd} />
  </label>
  <div class="msg">
    {#if note}<div role="status">{note}</div>{/if}
    {#if err}<div class="err" role="alert">{err}</div>{/if}
  </div>
</header>

{#if p}
  {#if !p.rides.length}
    <section class="band">
      <p class="mut">
        No rides yet. Add FIT files of your rides with power (races, hard workouts, ramp tests): the planner builds your power curve, CP and
        W′ from the best efforts across all of them. Add new rides any time; the old ones stay.
      </p>
    </section>
  {:else}
    {#if p.cp}
      <PowerCurve mmp={p.mmp} cp={Math.round(p.cp.cp)} wp={p.cp.wp / 1000} explain={false} />
    {:else}
      <section class="band">
        <p class="mut">Too little data at 2–20 min to fit CP and W′: add a ride with hard efforts of that length.</p>
      </section>
    {/if}
    <section class="band">
      {#snippet clearAll()}
        <button
          class="rm"
          class:armed
          onclick={removeAll}
          aria-label={armed ? `Confirm removing all ${plural(p?.rides.length ?? 0, 'ride')}` : 'Remove all rides'}
        >
          {armed ? 'Confirm remove all' : 'Remove all'}
        </button>
      {/snippet}
      <div class="head">
        <h2>Rides</h2>
        <!-- Narrow window: the table header is hidden, so the button sits here. -->
        <span class="narrow">{@render clearAll()}</span>
      </div>
      <p class="mut small">Bold: this ride holds your best for that duration. Removing a ride rebuilds the curve from the rest.</p>
      <div class="scroll">
        <table class="stack">
          <thead>
            <tr>
              <th>Date</th><th>File</th><th class="n">Length</th>
              {#each COLS as [, l]}<th class="n">{l}</th>{/each}
              <th class="n">Weight</th><th>{@render clearAll()}</th>
            </tr>
          </thead>
          <tbody>
            {#each p.rides as r (r.id)}
              <tr>
                <td data-l="Date">{day(r.start)}</td>
                <td data-l="File" class="name">{r.name}</td>
                <td data-l="Length" class="n">{fmtT(r.secs)}</td>
                {#each COLS as [d, l]}
                  <td data-l={l} class="n" class:best={top(r, d)}>{r.mmp[d] != null ? `${Math.round(r.mmp[d])} W` : '—'}</td>
                {/each}
                <td data-l="Weight" class="n">{r.weight ? `${r.weight} kg` : '—'}</td>
                <td><button class="rm" onclick={() => remove(r)} aria-label={`Remove ${r.name}`}>Remove</button></td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
  {/if}
{/if}

<style>
  .top {
    display: flex;
    flex-wrap: wrap;
    gap: 16px 32px;
    align-items: end;
    justify-content: space-between;
    padding-bottom: 8px;
  }
  .top h1 {
    font-size: clamp(34px, 5vw, 48px);
  }
  .src {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
    font-size: 14px;
    color: var(--mut);
    margin-top: 6px;
  }
  .src b {
    color: var(--ink);
    font-weight: 600;
  }
  .fbtn {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    padding: 8px 16px;
    border-radius: 10px;
    border: 1.5px solid var(--ink);
    cursor: pointer;
    font-weight: 600;
    background: var(--ink);
    color: var(--bg);
  }
  .fbtn input {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
  }
  .fbtn:focus-within {
    outline: 3px solid var(--b);
    outline-offset: 2px;
  }
  .fbtn[aria-busy='true'] {
    opacity: 0.6;
    cursor: progress;
  }
  .msg {
    flex-basis: 100%;
    font-size: 14px;
  }
  .msg:empty {
    display: none;
  }
  .name {
    overflow-wrap: anywhere;
  }
  .best {
    font-weight: 700;
  }
  .rm {
    min-height: 36px;
    padding: 4px 12px;
    border-radius: 8px;
    border: 1.5px solid var(--line);
    background: var(--bg);
    cursor: pointer;
  }
  .narrow {
    display: none;
  }
  @media (max-width: 600px) {
    .narrow {
      display: inline;
    }
  }
  .rm {
    white-space: nowrap;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 16px;
    align-items: center;
    justify-content: space-between;
  }
  .rm:hover,
  .rm.armed {
    border-color: var(--r);
    color: var(--r);
  }
  .rm:focus-visible {
    outline: 3px solid var(--b);
    outline-offset: 1px;
  }
</style>
