<script lang="ts">
  import { mmpAt, type Mmp } from './power';

  /** cp in W, wp in kJ */
  let { mmp, cp, wp, explain = true }: { mmp: Mmp; cp: number; wp: number; explain?: boolean } = $props();
  let W = $state(0),
    H = $state(0);
  const PAD = { l: 44, r: 12, t: 10, b: 26 };

  const g = $derived.by(() => {
    const ks = Object.keys(mmp)
      .map(Number)
      .sort((a, b) => a - b);
    if (!W || !H || !ks.length) return null;
    const maxP = Math.max(...ks.map((k) => mmp[k])) * 1.05,
      l0 = Math.log(ks[0]),
      l1 = Math.log(Math.max(3600, ks[ks.length - 1]));
    const X = (d: number) => PAD.l + ((Math.log(d) - l0) / (l1 - l0)) * (W - PAD.l - PAD.r);
    const Y = (p: number) => PAD.t + (1 - p / maxP) * (H - PAD.t - PAD.b);
    const vt = (
      [
        [1, '1s'],
        [5, '5s'],
        [15, '15s'],
        [60, '1m'],
        [300, '5m'],
        [1200, '20m'],
        [3600, '60m'],
      ] as [number, string][]
    ).filter(([d]) => !(W < 520 && (d === 15 || d === 3600)));
    const ht = [200, 400, 600, 800].filter((p) => p < maxP);
    const mod: string[] = [];
    for (let d = 60; d <= 3600; d *= 1.15) mod.push(`${X(d)},${Y(cp + (wp * 1000) / d)}`);
    return { X, Y, vt, ht, mod: mod.join(' '), line: ks.map((k) => `${X(k)},${Y(mmp[k])}`).join(' ') };
  });
  const at = (d: number) => Math.round(mmpAt(mmp, d) || 0);
</script>

<section class="band">
  <h2>Power curve</h2>
  <div class="fig" style="height:260px" bind:clientWidth={W} bind:clientHeight={H}>
    <svg role="img" aria-label="Power curve">
      {#if g}
        {#each g.vt as [d, t]}
          <line x1={g.X(d)} x2={g.X(d)} y1={PAD.t} y2={H - PAD.b} stroke="var(--line)" />
          <text x={g.X(d)} y={H - 8} font-size="12" text-anchor="middle" fill="var(--mut)">{t}</text>
        {/each}
        {#each g.ht as p}
          <text x={PAD.l - 6} y={g.Y(p) + 4} font-size="12" text-anchor="end" fill="var(--mut)">{p}</text>
          <line x1={PAD.l} x2={W - PAD.r} y1={g.Y(p)} y2={g.Y(p)} stroke="var(--line)" />
        {/each}
        <polyline points={g.mod} fill="none" stroke="var(--mut)" stroke-width="1.5" stroke-dasharray="5 4" />
        <line x1={PAD.l} x2={W - PAD.r} y1={g.Y(cp)} y2={g.Y(cp)} stroke="var(--b)" stroke-width="1.2" />
        <text x={W - PAD.r} y={g.Y(cp) - 6} font-size="12" text-anchor="end" fill="var(--b)">CP {cp} W</text>
        <polyline points={g.line} fill="none" stroke="var(--ink)" stroke-width="2.5" />
      {/if}
    </svg>
  </div>
  <p class="mut small">
    Solid line: your best values. Dashed: the CP + W′/t model used to count what you spend. 5 s: {at(5)} W, 1 min: {at(60)} W, 5 min: {at(
      300,
    )} W, 20 min: {at(1200)} W.
  </p>
  {#if explain}
    <details class="small mut" style="max-width:70ch;margin-top:16px">
      <summary>How it is calculated</summary>
      <p>
        The group rides at the set level. On the flat its pace depends on race length: up to 35 minutes about 105% of rival FTP (fitted to
        the 06.12 race), an hour ~97%, two hours ~86%, three ~80%. It doesn’t rest on descents (about 80% of the flat pace) and pushes
        harder on climbs, the shorter the climb the harder (up to 170% FTP on a short kicker). Group speed comes from physics (weight, CdA,
        rolling resistance, drafting); drag in the group is fitted to a large Rouvy race on 06.12. From that comes the power you need to
        stay with the group and, with the Skiba model, how your W′ above CP is spent and recovered. Where W′ drops to zero you will most
        likely get dropped. The model knows neither the game’s exact physics nor your rivals' tactics: it is a guide for the plan, not a
        prediction of the result.
      </p>
    </details>
  {/if}
</section>
