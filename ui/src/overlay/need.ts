import type { Tactic } from '../shared/types';

export type NeedSrc = 'start plan' | 'group' | 'plan';

/** The overlay's top "W need" value. In the Start zone it is the planned start power: a big start group
 * shows only the riders next to you on the leaderboard, so the live group pace reads far too low there. */
export function topNeed(zone: Tactic | null, needNow: number | null, planNeed: number): { w: number; src: NeedSrc } {
  if (zone?.type === 'start' && zone.p != null) return { w: zone.p, src: 'start plan' };
  return needNow != null ? { w: needNow, src: 'group' } : { w: planNeed, src: 'plan' };
}
