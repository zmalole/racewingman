import type { ZoneType } from '../shared/types';

/** Zone colour, table label and short strip label. */
export const TT: Record<ZoneType, { c: string; l: string; s: string }> = {
  wheel: { c: 'var(--g)', l: 'In the wheel', s: 'wheel' },
  pos: { c: 'var(--b)', l: 'Move up', s: 'move up' },
  weak: { c: 'var(--r)', l: 'Weak zone 3–20 min', s: '3–20 min' },
  hard: { c: 'var(--o)', l: 'Hard', s: 'hard' },
  rec: { c: 'light-dark(#b9cdf5,#2c3d63)', l: 'Recovery', s: 'recover' },
  sprint: { c: 'var(--ink)', l: 'Sprint', s: 'sprint' },
  attack: { c: '#7c3aed', l: 'My attack', s: 'attack' },
  start: { c: '#0e7490', l: 'Start', s: 'start' },
};
