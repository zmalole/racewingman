<script lang="ts">
  import { onMount } from 'svelte';
  import { onRoutes, routesAdd, routesClear, routesFetch, routesGet, routesPaste, routesRemove, routesSelect } from '../shared/api';
  import { fmtKm } from '../shared/format';
  import type { RouteSummary, RoutesView } from '../shared/types';

  let v = $state<RoutesView | null>(null);
  /** Result of the last action; stays until the next one. */
  let note = $state('');
  let err = $state('');
  let busy = $state(false);
  /** Route whose “Remove” was clicked once: a second click within 4 s removes it. */
  let armed = $state<string | null>(null);
  let armTimer: ReturnType<typeof setTimeout> | undefined;

  onMount(() => {
    let stop: (() => void) | undefined,
      gone = false;
    routesGet()
      .then((x) => (v = x))
      .catch((x) => (err = String(x)));
    onRoutes((x) => (v = x)).then((un) => (gone ? un() : (stop = un)));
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
      const r = await routesAdd(await Promise.all(files.map(async (f) => [f.name, await bytes(f)] as [string, number[]])));
      v = r.view;
      const parts = [`Added ${plural(r.added, 'route')}`];
      if (r.dup.length) parts.push(`already in the list: ${r.dup.join(', ')}`);
      note = parts.join('; ') + '.';
      if (r.failed.length) err = `Could not read: ${r.failed.join('; ')}`;
    } catch (x) {
      err = String(x);
    }
    busy = false;
    inp.value = '';
  }

  /** Pasted Rouvy geometry JSON. */
  let pasteOpen = $state(false);
  let pasteName = $state('');
  let pasteText = $state('');

  const focus = (el: HTMLElement) => el.focus();

  async function onPaste(e: SubmitEvent) {
    e.preventDefault();
    if (!pasteText.trim() || busy) return;
    busy = true;
    note = '';
    err = '';
    try {
      const r = await routesPaste(pasteName, pasteText);
      v = r.view;
      if (r.added) {
        note = `Added ${pasteName.trim() || 'Pasted route'}.`;
        pasteName = '';
        pasteText = '';
        pasteOpen = false;
      } else {
        note = `Already in the list: ${r.dup.join(', ')}.`;
      }
    } catch (x) {
      err = String(x);
    }
    busy = false;
  }

  /** MyWhoosh event or mywhooshinfo.com route link; the backend fetches the profile. */
  let linkOpen = $state(false);
  let linkName = $state('');
  let linkUrl = $state('');

  async function onLink(e: SubmitEvent) {
    e.preventDefault();
    if (!linkUrl.trim() || busy) return;
    busy = true;
    note = '';
    err = '';
    try {
      const r = await routesFetch(linkName, linkUrl);
      v = r.view;
      if (r.added) {
        note = `Added ${r.name ?? 'MyWhoosh route'}.` + (r.warning ? ` ${r.warning}` : '');
        linkName = '';
        linkUrl = '';
        linkOpen = false;
      } else {
        note = `Already in the list: ${r.dup.join(', ')}.`;
      }
    } catch (x) {
      err = String(x);
    }
    busy = false;
  }

  async function plan(r: RouteSummary) {
    err = '';
    try {
      v = await routesSelect(r.id);
      note = `Planning ${r.name}.`;
    } catch (x) {
      err = String(x);
    }
  }

  async function remove(r: RouteSummary) {
    if (armed !== r.id) {
      armed = r.id;
      clearTimeout(armTimer);
      armTimer = setTimeout(() => (armed = null), 4000);
      return;
    }
    armed = null;
    err = '';
    try {
      const wasPlanned = v?.selected === r.id;
      v = await routesRemove(r.id);
      note = `Removed ${r.name}.` + (wasPlanned ? ' The planner has no route now: pick another one.' : '');
    } catch (x) {
      err = String(x);
    }
  }

  async function removeAll() {
    if (armed !== '*all') {
      armed = '*all';
      clearTimeout(armTimer);
      armTimer = setTimeout(() => (armed = null), 4000);
      return;
    }
    armed = null;
    err = '';
    try {
      v = await routesClear();
      note = 'Removed all routes. The planner has no route now: add one.';
    } catch (x) {
      err = String(x);
    }
  }

  const day = (t: number) => new Date(t * 1000).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });

  /** Mini elevation profile, 160×36. */
  function spark(a: number[]) {
    if (a.length < 2) return null;
    const lo = Math.min(...a),
      hi = Math.max(...a),
      span = Math.max(hi - lo, 20);
    const pts = a.map((y, i) => `${((i / (a.length - 1)) * 160).toFixed(1)},${(34 - ((y - lo) / span) * 30).toFixed(1)}`);
    return { line: pts.join(' '), area: `0,36 ${pts.join(' ')} 160,36` };
  }
</script>

<header class="band top">
  <div>
    <h1>Routes</h1>
    {#if v}
      <div class="src">
        <span><b>{plural(v.routes.length, 'route')}</b></span>
        <span>Planning: <b>{v.routes.find((r) => r.id === v?.selected)?.name ?? 'none'}</b></span>
      </div>
    {/if}
  </div>
  <div class="acts-top">
    <label class="fbtn pri" aria-busy={busy}>
      {busy ? 'Reading…' : 'Add GPX or FIT files'}<input type="file" accept=".gpx,.fit" multiple disabled={busy} onchange={onAdd} />
    </label>
    <button
      class="fbtn"
      aria-expanded={linkOpen}
      aria-controls="link"
      onclick={() => {
        linkOpen = !linkOpen;
        pasteOpen = false;
      }}
    >
      {linkOpen ? 'Close MyWhoosh link' : 'Add from MyWhoosh link'}
    </button>
    <button
      class="fbtn"
      aria-expanded={pasteOpen}
      aria-controls="paste"
      onclick={() => {
        pasteOpen = !pasteOpen;
        linkOpen = false;
      }}
    >
      {pasteOpen ? 'Close Rouvy paste' : 'Add from Rouvy (paste JSON)'}
    </button>
  </div>
  <div class="msg">
    {#if note}<div role="status">{note}</div>{/if}
    {#if err}<div class="err" role="alert">{err}</div>{/if}
  </div>
</header>

{#if linkOpen}
  <section class="band" id="link">
    <h2>Add a MyWhoosh route</h2>
    <form class="paste" onsubmit={onLink}>
      <div class="help">
        <p class="mut small">
          Paste a MyWhoosh event link, or the event’s course details link on mywhooshinfo.com. The app downloads the route profile from
          there. Only distance and elevation are kept.
        </p>
        <p class="mut small">
          RaceWingman is not affiliated with or endorsed by MyWhoosh or MyWhooshInfo. Only import routes you have access to, and only for
          your own use.
        </p>
      </div>
      <label>
        Event or route link
        <input type="url" use:focus bind:value={linkUrl} spellcheck="false" placeholder="https://event.mywhoosh.com/event/detail/…" />
      </label>
      <label>Route name <input type="text" bind:value={linkName} placeholder="Leave empty to use the event’s name" /></label>
      <div class="row">
        <button type="submit" class="btn pri" disabled={busy || !linkUrl.trim()}>{busy ? 'Fetching…' : 'Add route'}</button>
        <button type="button" class="btn" onclick={() => (linkOpen = false)}>Cancel</button>
      </div>
    </form>
  </section>
{/if}

{#if pasteOpen}
  <section class="band" id="paste">
    <h2>Add a Rouvy route</h2>
    <form class="paste" onsubmit={onPaste}>
      <div class="help">
        <p class="mut small">
          Works with the route geometry JSON that Rouvy’s web app loads for a route page. Only distance and elevation are kept.
        </p>
        <p class="mut small">
          RaceWingman is not affiliated with or endorsed by Rouvy. Only import routes you have access to, and only for your own use.
        </p>
      </div>
      <label>Route name <input type="text" bind:value={pasteName} placeholder="Rouvy route" /></label>
      <label>
        Rouvy geometry JSON
        <textarea
          rows="6"
          use:focus
          bind:value={pasteText}
          spellcheck="false"
          placeholder={'{"geometry":[{"latitude":…,"longitude":…,"altitude":…,"distance":…}, …]}'}></textarea>
      </label>
      <div class="row">
        <button type="submit" class="btn pri" disabled={busy || !pasteText.trim()}>{busy ? 'Reading…' : 'Add route'}</button>
        <button type="button" class="btn" onclick={() => (pasteOpen = false)}>Cancel</button>
      </div>
    </form>
  </section>
{/if}

{#if v}
  <section class="band">
    {#if !v.routes.length}
      <p class="mut">
        No routes yet. Add a GPX of the race course or a FIT of a ride on it, or import one from MyWhoosh or Rouvy (only distance and
        elevation are used). Routes stay here, so next time you just pick one.
      </p>
    {:else}
      {#snippet clearAll()}
        <button
          class="btn rm"
          class:armed={armed === '*all'}
          onclick={removeAll}
          aria-label={armed === '*all' ? `Confirm removing all ${plural(v?.routes.length ?? 0, 'route')}` : 'Remove all routes'}
        >
          {armed === '*all' ? 'Confirm remove all' : 'Remove all'}
        </button>
      {/snippet}
      <!-- Narrow window: the table header is hidden, so the button sits above the cards. -->
      <div class="bar narrow">{@render clearAll()}</div>
      <div class="scroll">
        <table class="stack">
          <thead>
            <tr>
              <th>Profile</th><th>Route</th><th class="n">Distance</th><th class="n">Climbing</th><th>Added</th><th class="acts-h">
                {@render clearAll()}
              </th>
            </tr>
          </thead>
          <tbody>
            {#each v.routes as r (r.id)}
              {@const s = spark(r.spark)}
              {@const on = r.id === v.selected}
              <tr class:on>
                <td data-l="Profile">
                  {#if s}<svg class="spark" viewBox="0 0 160 36" preserveAspectRatio="none" aria-hidden="true">
                      <polygon points={s.area} fill="var(--card)" /><polyline
                        points={s.line}
                        fill="none"
                        stroke="var(--ink)"
                        stroke-width="1.5"
                        vector-effect="non-scaling-stroke"
                      />
                    </svg>{/if}
                </td>
                <td data-l="Route" class="name">{r.name}</td>
                <td data-l="Distance" class="n">{fmtKm(r.total)} km</td>
                <td data-l="Climbing" class="n">+{Math.round(r.gain)} m</td>
                <td data-l="Added">{day(r.added)}</td>
                <td class="acts">
                  {#if on}
                    <span class="tag">Planned</span>
                  {:else}
                    <button class="btn pri" onclick={() => plan(r)}>Plan this route</button>
                  {/if}
                  <button
                    class="btn rm"
                    class:armed={armed === r.id}
                    onclick={() => remove(r)}
                    aria-label={armed === r.id ? `Confirm removing ${r.name}` : `Remove ${r.name}`}
                  >
                    {armed === r.id ? 'Confirm remove' : 'Remove'}
                  </button>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>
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
  .acts-top {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .fbtn {
    font: inherit;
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
  .fbtn:not(.pri) {
    background: var(--bg);
    color: var(--ink);
  }
  .fbtn:focus-visible,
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
  td {
    vertical-align: middle;
  }
  tr.on td {
    background: var(--card);
  }
  tr.on td:first-child {
    box-shadow: inset 3px 0 0 var(--b);
  }
  .spark {
    display: block;
    width: 160px;
    height: 36px;
  }
  .name {
    overflow-wrap: anywhere;
    font-weight: 600;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    justify-content: flex-end;
  }
  /* Action column: every button and the Planned tag share one width, so the rows line up. */
  .btn,
  .tag {
    box-sizing: border-box;
    width: 160px;
    justify-content: center;
    text-align: center;
  }
  .btn {
    min-height: 36px;
    padding: 4px 12px;
    border-radius: 8px;
    border: 1.5px solid var(--line);
    background: var(--bg);
    cursor: pointer;
    white-space: nowrap;
  }
  .btn.pri {
    border-color: var(--ink);
    font-weight: 600;
  }
  .btn:focus-visible {
    outline: 3px solid var(--b);
    outline-offset: 1px;
  }
  .rm:hover,
  .rm.armed {
    border-color: var(--r);
    color: var(--r);
  }
  .tag {
    display: inline-flex;
    align-items: center;
    min-height: 36px;
    padding: 4px 12px;
    border: 1.5px solid var(--b);
    border-radius: 8px;
    background: var(--b);
    color: #fff;
    font-weight: 600;
  }
  .paste {
    display: grid;
    gap: 12px;
    margin-top: 8px;
  }
  .paste .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .paste .help {
    display: grid;
    gap: 4px;
  }
  .paste .help p {
    margin: 0;
  }
  .paste label {
    display: grid;
    gap: 4px;
    font-size: 14px;
    font-weight: 600;
  }
  .paste input,
  .paste textarea {
    font: inherit;
    font-weight: 400;
    color: var(--ink);
    background: var(--bg);
    border: 1.5px solid var(--line);
    border-radius: 8px;
    padding: 8px 10px;
  }
  .paste input {
    max-width: 360px;
  }
  .paste textarea {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 12px;
    resize: vertical;
    width: 100%;
    box-sizing: border-box;
  }
  .paste input:focus-visible,
  .paste textarea:focus-visible {
    outline: 3px solid var(--b);
    outline-offset: 1px;
  }
  .btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .bar {
    display: flex;
    justify-content: flex-end;
    margin-bottom: 8px;
  }
  .narrow {
    display: none;
  }
  @media (max-width: 600px) {
    .narrow {
      display: flex;
    }
  }
  .acts-h {
    text-align: end;
  }
</style>
