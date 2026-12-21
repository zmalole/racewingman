// Same formatting as the Swift overlay / planner.
export const fmtKm = (m: number) => (Math.max(0, m) / 1000).toFixed(1);
export const fmtDist = (m: number) => (m < 1000 ? `${Math.max(0, Math.round(m / 10) * 10)} m` : `${fmtKm(m)} km`);
export const gradeColor = (g: number) => (g >= 0.08 ? '#e5302a' : g >= 0.05 ? '#ff8a00' : g >= 0.02 ? '#ffcc00' : '#4a5159');
/** 1:05:09 or 25:09 */
export const fmtT = (s: number) => {
  s = Math.round(s);
  const h = Math.floor(s / 3600),
    m = Math.floor((s % 3600) / 60),
    x = s % 60;
  return h ? `${h}:${String(m).padStart(2, '0')}:${String(x).padStart(2, '0')}` : `${m}:${String(x).padStart(2, '0')}`;
};
/** Short efforts in seconds, longer as time. */
export const fmtD = (s: number) => (s < 90 ? `${Math.round(s)} s` : fmtT(s));
/** Fixed decimals, e.g. "4.2". */
export const dec = (x: number, digits = 1) => x.toFixed(digits);
/** Profile fill: CSS vars so it follows the theme. */
export const gradeVar = (g: number) => (g >= 0.08 ? 'var(--r)' : g >= 0.05 ? 'var(--o)' : g >= 0.02 ? 'var(--y)' : 'var(--g)');
