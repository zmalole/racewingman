<script lang="ts">
  import type { St } from './state';
  import { fitCP } from './power';

  let { st = $bindable(), onreset }: { st: St; onreset: () => void } = $props();
  const fit = $derived(fitCP(st.mmp));
</script>

<section class="band">
  <h2>Race and rider</h2>
  <div class="grid">
    <div class="fld">
      <label for="pack">Group level, rival FTP (W/kg)</label><input
        id="pack"
        type="number"
        step="0.1"
        min="1.5"
        max="6"
        bind:value={st.pack}
      />
      <div class="h">A typical rider in your category</div>
    </div>
    <div class="fld">
      <label for="aggr">Race character</label>
      <select id="aggr" bind:value={st.aggr}>
        <option value={0.92}>Calm</option><option value={1}>Normal</option><option value={1.08}>Aggressive, with attacks</option>
      </select>
    </div>
    <div class="fld"><label for="laps">Laps</label><input id="laps" type="number" min="1" max="20" step="1" bind:value={st.laps} /></div>
    <div class="fld">
      <label for="startD">Start surge, s</label><input id="startD" type="number" min="0" max="300" step="5" bind:value={st.startD} />
      <div class="h">Big Rouvy fields stay at 50+ km/h for ~3 min before it splits. 0 = no surge</div>
    </div>
    <div class="fld">
      <div class="chk">
        <input type="checkbox" id="draft" bind:checked={st.draft} /><label for="draft" style="margin:0;color:var(--ink)">Drafting on</label>
      </div>
      <div class="h">Untick if the Rouvy race has no drafting</div>
    </div>
    <div class="fld">
      <label for="mass">Your weight, kg</label><input id="mass" type="number" step="0.5" min="35" max="150" bind:value={st.mass} />
    </div>
    <div class="fld">
      <label for="bike">Bike, kg</label><input id="bike" type="number" step="0.5" min="5" max="20" bind:value={st.bike} />
    </div>
    <div class="fld">
      <label for="cp">CP, W</label><input id="cp" type="number" step="1" min="80" max="600" bind:value={st.cp} />
      <div class="h">{fit ? `From your curve: CP ≈ ${Math.round(fit.cp)} W, W′ ≈ ${(fit.wp / 1000).toFixed(1)} kJ` : ''}</div>
    </div>
    <div class="fld"><label for="wp">W′, kJ</label><input id="wp" type="number" step="0.5" min="5" max="45" bind:value={st.wp} /></div>
    <div class="fld">
      <label for="cda">Position on the bike</label>
      <select id="cda" bind:value={st.cda}>
        <option value={0.36}>Hoods</option><option value={0.32}>Drops</option><option value={0.27}>Aero</option>
      </select>
    </div>
  </div>
  <p style="margin-top:16px">
    <button class="reset" onclick={onreset}>Reset settings</button> <span class="mut small">Your routes and rides stay.</span>
  </p>
</section>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 14px 20px;
  }
  .fld label {
    display: block;
    font-size: 14px;
    color: var(--mut);
    margin-bottom: 4px;
  }
  .fld input,
  .fld select {
    width: 100%;
    min-height: 44px;
    padding: 8px 10px;
    border: 1.5px solid var(--line);
    border-radius: 10px;
    background: var(--bg);
  }
  .fld input:focus,
  .fld select:focus {
    outline: 3px solid var(--b);
    outline-offset: 1px;
  }
  .fld .h {
    font-size: 13px;
    color: var(--mut);
    margin-top: 4px;
  }
  .chk {
    display: flex;
    gap: 10px;
    align-items: center;
    min-height: 44px;
  }
  .chk input {
    width: 22px;
    height: 22px;
  }
</style>
