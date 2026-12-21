// Display-only helpers over the power curve (same maths as race_core::power).
export type Mmp = Record<string, number>;

const keys = (env: Mmp) =>
  Object.keys(env)
    .map(Number)
    .sort((a, b) => a - b);

/** Log-interpolated best power for d seconds; null beyond the data. */
export function mmpAt(env: Mmp, d: number): number | null {
  const ks = keys(env);
  if (!ks.length) return 0;
  if (d <= ks[0]) return env[ks[0]];
  for (let i = 1; i < ks.length; i++)
    if (d <= ks[i]) {
      const a = ks[i - 1],
        b = ks[i],
        f = (Math.log(d) - Math.log(a)) / (Math.log(b) - Math.log(a));
      return env[a] + (env[b] - env[a]) * f;
    }
  return null;
}

/** Linear work–time fit on 2–20 min: CP (W) and W′ (J). */
export function fitCP(env: Mmp): { cp: number; wp: number } | null {
  const t = keys(env).filter((d) => d >= 120 && d <= 1200);
  if (t.length < 3) return null;
  const W = t.map((d) => d * env[d]),
    n = t.length;
  const tm = t.reduce((a, b) => a + b) / n,
    wm = W.reduce((a, b) => a + b) / n;
  let sxy = 0,
    sxx = 0;
  for (let i = 0; i < n; i++) {
    sxy += (t[i] - tm) * (W[i] - wm);
    sxx += (t[i] - tm) ** 2;
  }
  const cp = sxy / sxx;
  return { cp, wp: Math.max(5000, wm - cp * tm) };
}
