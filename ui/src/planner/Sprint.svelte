<script lang="ts">
  import type { PlannerOutput } from '../shared/types';

  let { out }: { out: PlannerOutput } = $props();
  const S = $derived(out.sim),
    b = $derived(out.sprint);
  const s15 = $derived(S.sprint.find((s) => s.d === 15)!);
  const loss = $derived(1 - s15.avail / (s15.fresh || s15.avail));
  const left = $derived(Math.round((S.wEnd / (out.wp * 1000)) * 100));
</script>

<section class="band">
  <h2>Finish sprint</h2>
  <p style="max-width:70ch">
    {#if loss < 0.03}
      At the finish you still have {left}% W′, so your sprint is nearly fresh. Plan: <b>start ~{b.m} m out</b>, {b.d} seconds at {Math.round(
        b.p,
      )} W.
    {:else}
      By the finish your sprint will drop by about {Math.round(loss * 100)}%: your W′ was spent on the climbs. A short sprint pays off more
      than a long one: <b>start ~{b.m} m out</b>, {b.d} seconds at {Math.round(b.p)} W.
    {/if}
  </p>
  <div class="scroll">
    <table>
      <thead><tr><th>Duration</th><th class="n">Fresh</th><th class="n">At the finish</th></tr></thead>
      <tbody>
        {#each S.sprint as s}
          <tr>
            <td>{s.d} s</td><td class="n">{s.fresh == null ? '—' : Math.round(s.fresh) + ' W'}</td><td class="n">
              {Math.round(s.avail)} W
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>
