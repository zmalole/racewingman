<script lang="ts">
  import { dec, fmtD, fmtKm } from '../shared/format';
  import type { PlannerOutput } from '../shared/types';

  let { out, mass }: { out: PlannerOutput; mass: number } = $props();
  const W0 = $derived(out.wp * 1000);
  const LBL = { low: 'easy', mid: 'at the limit', high: 'dropped' };
</script>

<section class="band">
  <h2>Key climbs</h2>
  {#if out.sim.climbs.length}
    <p class="mut small">
      Climbs longer than 300 m with an average grade of 2.5% or more. “Of max” is the share of your best power for the same duration that
      you need to stay with the group.
    </p>
    <table class="stack">
      <thead>
        <tr>
          <th>Climb</th><th class="n">Start</th><th class="n">Length / grade</th><th class="n">Time</th><th class="n">Needed</th><th
            class="n"
          >
            Of max
          </th><th class="n">W′ after</th><th>Verdict</th>
        </tr>
      </thead>
      <tbody>
        {#each out.sim.climbs as c}
          <tr>
            <td data-l="Climb"><span class="cn">{c.n}</span></td>
            <td class="n" data-l="Start">{fmtKm(c.x)} km</td>
            <td class="n" data-l="Length / grade">{fmtKm(c.len)} km · {dec(c.g * 100)}%</td>
            <td class="n" data-l="Time">{fmtD(c.t)}</td>
            <td class="n" data-l="Needed">{Math.round(c.pUser)} W · {dec(c.pUser / mass)} W/kg</td>
            <td class="n" data-l="Of max">{c.pct ? Math.round(c.pct * 100) + '%' : '—'}</td>
            <td class="n" data-l="W′ after">{Math.round((Math.max(0, c.wAfter) / W0) * 100)}%</td>
            <td data-l="Verdict"><span class="risk {c.risk}">{LBL[c.risk]}</span></td>
          </tr>
        {/each}
      </tbody>
    </table>
  {:else}
    <p class="mut small">No notable climbs on the route: the race will be decided on the flat and in the sprint.</p>
  {/if}
</section>

<style>
  .risk {
    display: inline-block;
    padding: 2px 8px;
    border-radius: 6px;
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
  }
  .risk.low {
    background: light-dark(#e8ecf0, #262a2f);
  }
  .risk.mid {
    background: var(--y);
    color: #121417;
  }
  .risk.high {
    background: var(--r);
    color: #fff;
  }
  .cn {
    display: inline-grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--ink);
    color: var(--bg);
    font-weight: 700;
    font-size: 13px;
  }
</style>
