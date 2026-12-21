<script lang="ts">
  import { dec, fmtKm, fmtT } from '../shared/format';
  import type { PlannerOutput } from '../shared/types';

  let { out, pack }: { out: PlannerOutput; pack: number } = $props();

  const S = $derived(out.sim),
    W0 = $derived(out.wp * 1000),
    low = $derived(S.minW / W0);
  const s15 = $derived(S.sprint.find((x) => x.d === 15)!);

  const kpis = $derived([
    [fmtT(S.time), 'expected race time'],
    [`${Math.round(Math.max(0, low) * 100)}%`, `lowest W′, at ${fmtKm(S.minAt)} km`],
    [`${Math.round((S.wEnd / W0) * 100)}%`, 'W′ left at the finish'],
    [`${Math.round(s15.avail)} W`, `15 s sprint (fresh: ${Math.round(s15.fresh ?? 0)})`],
    [`${Math.round(S.ifFlat * 100)}%`, `group pace on the flat, of rival FTP (${Math.round(pack * 72 * S.ifFlat)} W for a 72 kg rider)`],
  ]);

  // Only numbers are interpolated into these, so {@html} is safe.
  const advice = $derived.by(() => {
    const adv: string[] = [];
    const worst = [...S.climbs].sort((a, b) => a.wAfter - b.wAfter)[0];
    if (S.minW < 0)
      adv.push(
        `<b>This is where you will probably get dropped: ${fmtKm(S.minAt)} km.</b> Staying on takes more than you have. Options: get to the front of the group before the climb and drift back as it goes on, or let go for 5–10 seconds and catch up on the descent.`,
      );
    else if (worst)
      adv.push(
        `Climb ${worst.n} (${fmtKm(worst.x)} km, ${fmtKm(worst.len)} km at ${dec(worst.g * 100)}%) will eat the most of your W′. Hold ${Math.round(worst.pUser)} W steady, no surge at the bottom: after it you’ll have ${Math.round((Math.max(0, worst.wAfter) / W0) * 100)}% left.`,
      );
    const hard = S.climbs.filter((c) => c.risk !== 'low');
    if (hard.length)
      adv.push(
        `${hard.length > 1 ? 'Climbs' : 'Climb'} ${hard.map((c) => c.n).join(', ')} ${hard.length > 1 ? 'need' : 'needs'} ${Math.round(Math.max(...hard.map((c) => c.pct || 0)) * 100)}% of your max for that duration. That’s threshold work: ride steady, don’t answer attacks and don’t take pulls.`,
      );
    else adv.push('Between climbs, sit deeper in the group: every extra surge above CP eats into your finish sprint.');
    const b = out.sprint;
    adv.push(
      `Finish: start the sprint about ${b.m} m before the line (${b.d} s at ${Math.round(b.p)} W). This is your strength: don’t go earlier.`,
    );
    return adv;
  });
</script>

<section class="band">
  <div class="kpis">
    {#each kpis as [n, l], i}
      <div class="kpi">
        <div class="num" style={i === 1 && low < 0.05 ? 'color:var(--r)' : ''}>{n}</div>
        <div class="l">{l}</div>
      </div>
    {/each}
  </div>
  <ol class="advice">
    {#each advice as a}<li>{@html a}</li>{/each}
  </ol>
</section>

<style>
  .kpis {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 12px;
  }
  .kpi {
    background: var(--card);
    border-radius: 12px;
    padding: 14px 16px;
  }
  .kpi .num {
    font-size: clamp(32px, 4vw, 44px);
  }
  .kpi .l {
    font-size: 14px;
    color: var(--mut);
  }
  .advice {
    margin-top: 20px;
    max-width: 70ch;
  }
  .advice li {
    margin-bottom: 8px;
  }
</style>
