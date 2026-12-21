<script lang="ts">
  import { dec } from '../shared/format';
  import type { PlannerOutput } from '../shared/types';
  import type { St } from './state';

  let { st = $bindable(), out }: { st: St; out: PlannerOutput } = $props();

  const OPTS = [10, 15, 20, 30, 45, 60, 90, 120];
  const W0 = $derived(out.wp * 1000);
  const pc = (w: number) => Math.round((Math.max(0, w) / W0) * 100);
  let msg = $state('');

  function add() {
    msg = '';
    st.attacks.push({ km: Math.round((out.route.total * 0.75) / 100) / 10, d: 20 });
  }
  function suggest() {
    if (!out.suggestedAttacks.length) {
      msg =
        'No spots suit your profile: on the short climbs the group is as strong as you, or you lack W′. Your chance is the finish sprint.';
      return;
    }
    msg = '';
    st.attacks = out.suggestedAttacks.map((a) => ({ ...a }));
  }
</script>

<section class="band">
  <h2>My attacks</h2>
  <p class="mut small" style="max-width:70ch">
    {msg ||
      (st.attacks.length
        ? 'Power is your max from the power curve for that duration, allowing for what you’ve spent by then. Attacks are included in the W′ balance and the sprint.'
        : 'No attacks. Add one, or press “Suggest” to find short climbs where your 10–60 s power beats the group’s.')}
  </p>
  {#if st.attacks.length}
    <table class="stack atk">
      <thead><tr><th>Km</th><th>Duration</th><th class="n">Target</th><th class="n">W′ before → after</th><th></th></tr></thead>
      <tbody>
        {#each st.attacks as a, k}
          {@const z = out.attacks[k]}
          <tr>
            <td data-l="Km">
              <input type="number" step="0.1" min="0" max={out.route.total / 1000 - 0.1} bind:value={a.km} aria-label="Attack kilometre" />
            </td>
            <td data-l="Duration">
              <select bind:value={a.d} aria-label="Attack duration">
                {#each OPTS.includes(a.d) ? OPTS : [...OPTS, a.d].sort((x, y) => x - y) as d}<option value={d}>{d} s</option>{/each}
              </select>
            </td>
            <td class="n" data-l="Target">{z ? `${z.p} W · ${dec(z.p / st.mass)} W/kg` : '—'}</td>
            <td class="n" data-l="W′ before → after">{z ? `${pc(z.w0)}% → ${pc(z.w0 - z.cost)}%` : '—'}</td>
            <td><button class="reset" onclick={() => st.attacks.splice(k, 1)}>Delete</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <div class="atkbar">
    <button class="reset" onclick={add}>Add attack</button>
    <button class="reset" onclick={suggest}>Suggest from my profile</button>
  </div>
</section>

<style>
  .atk input,
  .atk select {
    min-height: 44px;
    padding: 6px 8px;
    border: 1.5px solid var(--line);
    border-radius: 10px;
    background: var(--bg);
    width: 7em;
  }
  .atk input:focus,
  .atk select:focus {
    outline: 3px solid var(--b);
    outline-offset: 1px;
  }
  .atkbar {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 12px;
  }
</style>
