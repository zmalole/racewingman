<script lang="ts">
  import { openOverlay, openProfile, openRoutes } from '../shared/api';
  import { fmtKm } from '../shared/format';
  import type { PlannerOutput } from '../shared/types';
  import type { St } from './state';

  let { st = $bindable(), out, err, rides }: { st: St; out: PlannerOutput | null; err: string; rides: number } = $props();
  /** Window open problems. */
  let note = $state('');
</script>

<header class="band top">
  <div>
    <h1>
      Race plan{#if out}{' · '}{fmtKm(out.route.total)} km, +{Math.round(out.route.gain)} m{/if}
    </h1>
    <div class="src">
      <span>Route: <b>{st.routeSrc || 'none selected'}</b></span><span>
        Profile: <b>{rides ? `${rides} ${rides === 1 ? 'ride' : 'rides'}` : 'no rides yet'}</b>
      </span>
    </div>
  </div>
  <div class="files">
    <button class="fbtn pri" onclick={() => openRoutes().catch((x) => (note = String(x)))}>Routes</button>
    <button class="fbtn" onclick={() => openProfile().catch((x) => (note = String(x)))}>Cyclist profile</button>
    <button class="fbtn" onclick={() => openOverlay().catch((x) => (note = String(x)))}>Open overlay</button>
  </div>
  <div class="err" role="alert">{err || note}</div>
</header>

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
    font-size: clamp(34px, 5vw, 52px);
  }
  .files {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .fbtn {
    font: inherit;
    color: inherit;
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 8px 16px;
    border-radius: 10px;
    border: 1.5px solid var(--ink);
    cursor: pointer;
    font-weight: 600;
    background: var(--bg);
  }
  .fbtn.pri {
    background: var(--ink);
    color: var(--bg);
  }
  .fbtn:focus-visible {
    outline: 3px solid var(--b);
    outline-offset: 2px;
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
  .err:empty {
    display: none;
  }
</style>
