<script lang="ts">
  import { fmtKm } from '../shared/format';
  import type { PlannerOutput } from '../shared/types';
  import { TT } from './zones';

  let { out }: { out: PlannerOutput } = $props();
  // Short "sit in the wheel" gaps would only clutter the table.
  const rows = $derived(out.zones.filter((o) => o.type !== 'wheel' || o.x1 - o.x0 > 2000));
</script>

<section class="band">
  <h2>Plan by kilometre</h2>
  <table class="stack">
    <thead><tr><th class="n">Km</th><th class="mode">Mode</th><th>What to do</th></tr></thead>
    <tbody>
      {#each rows as o}
        <tr>
          <td class="n" data-l="Km">{fmtKm(o.x0)}–{fmtKm(o.x1)}</td>
          <td class="mode" data-l="Mode"><span class="tag" style="--c:{TT[o.type].c}"></span>{TT[o.type].l}</td>
          <td data-l="What to do">{o.txt}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</section>

<style>
  /* Swatch + label on one line; the column sizes to its longest label and "What to do" takes the rest. */
  .mode {
    white-space: nowrap;
  }
  .tag {
    display: inline-block;
    width: 12px;
    height: 12px;
    border-radius: 3px;
    background: var(--c);
    margin-right: 8px;
    vertical-align: -1px;
  }
</style>
