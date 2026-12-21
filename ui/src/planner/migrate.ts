import type { St } from './state';

/** The route that used to ship with the app; saves still holding it start with no route. */
export const OLD_BUILTIN_ROUTE = 'Road Stage 2026 · Hradec Králové (Rouvy 321966)';

/** A save as read from localStorage: older ones also carry the label fields. */
export type Saved = St & { mmpSrc?: unknown; rides?: unknown };

/**
 * Brings a save up to date (changes and returns it). The power curve always comes from the profile.
 * Older saves: drop the label fields and the built-in route they started from. Their CP/W′ came from
 * the old passport, so with no rides they are refitted; a current save keeps what the user typed.
 */
export function migrate(saved: Saved, mmp: Record<string, number>, hasRides: boolean): St {
  const legacy = 'mmpSrc' in saved || 'rides' in saved;
  delete saved.mmpSrc;
  delete saved.rides;
  if (saved.routeSrc === OLD_BUILTIN_ROUTE) {
    saved.routeSrc = '';
    saved.routeAlt = [];
  }
  saved.mmp = mmp;
  if (legacy && !hasRides) {
    saved.cp = null;
    saved.wp = null;
  }
  return saved;
}
