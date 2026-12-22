// Hand-written mirror of race_core::Plan for now; replaced by generated bindings (specta) later.
export interface Tactic {
  x0: number;
  x1: number;
  label: string;
  txt: string;
  color: string;
  type?: string;
  dur?: number;
  p?: number;
}
export interface Climb {
  x: number;
  n: number;
  risk: string;
}
export interface Plan {
  name: string;
  total: number;
  step: number;
  alt: number[];
  grade: number[];
  need: number[];
  speed: number[];
  wbal: number[];
  tactics: Tactic[];
  climbs: Climb[];
  mass: number | null;
  cp: number | null;
  sprintP: number | null;
  sprintD: number | null;
  p30: number | null;
  p60: number | null;
  wp: number | null;
  mmp: Record<string, number> | null;
}

export interface AttackInput {
  km: number;
  d: number;
}
export interface PlannerInputs {
  pack: number;
  aggr: number;
  laps: number;
  draft: boolean;
  mass: number;
  bike: number;
  cp: number | null;
  wp: number | null;
  cda: number;
  startD: number;
  mmp: Record<string, number>;
  routeSrc: string;
  routeAlt: number[];
  attacks: AttackInput[];
}
export interface Seg {
  x: number;
  len: number;
  alt: number;
  g: number;
}
export interface Route {
  segs: Seg[];
  total: number;
  gain: number;
}
export interface TracePoint {
  x: number;
  t: number;
  p: number;
  v: number;
  w: number;
}
export type Risk = 'low' | 'mid' | 'high';
export interface SimClimb {
  n: number;
  i0: number;
  i1: number;
  x: number;
  len: number;
  gain: number;
  g: number;
  packP: number;
  t: number;
  e: number;
  pUser: number;
  pct: number | null;
  wBefore: number;
  wAfter: number;
  cost: number;
  risk: Risk;
}
export interface SprintOption {
  d: number;
  fresh: number | null;
  avail: number;
}
export interface SimResult {
  trace: TracePoint[];
  climbs: SimClimb[];
  time: number;
  minW: number;
  minAt: number;
  wEnd: number;
  sprint: SprintOption[];
  ifFlat: number;
}
export type ZoneType = 'wheel' | 'pos' | 'weak' | 'hard' | 'rec' | 'sprint' | 'attack' | 'start';
export interface Zone {
  type: ZoneType;
  x0: number;
  x1: number;
  d: number | null;
  p: number | null;
  txt: string;
}
export interface PlannedAttack {
  x0: number;
  x1: number;
  p: number;
  d: number;
  w0: number;
  cost: number;
}
export interface SprintPick {
  d: number;
  p: number;
  m: number;
}
export interface CpFit {
  cp: number;
  wp: number;
}
/** Cyclist profile (`profile.rs`): rides and the curve built from them. */
export interface Ride {
  id: string;
  name: string;
  start: number | null;
  secs: number;
  weight: number | null;
  mmp: Record<string, number>;
}
export interface ProfileView {
  rides: Ride[];
  mmp: Record<string, number>;
  cp: CpFit | null;
  weight: number | null;
}
export interface AddResult {
  view: ProfileView;
  added: number;
  dup: string[];
  failed: string[];
}

/** Route library (`routes.rs`). `spark`: altitude at evenly spaced points for the mini profile. */
export interface RouteSummary {
  id: string;
  name: string;
  added: number;
  total: number;
  gain: number;
  spark: number[];
}
export interface RoutesView {
  routes: RouteSummary[];
  selected: string | null;
}
export interface SelectedRoute {
  id: string;
  name: string;
  alt: number[];
}
export interface RoutesAddResult {
  view: RoutesView;
  added: number;
  dup: string[];
  failed: string[];
  /** Name the route got (single-route imports: paste, link). */
  name?: string;
  /** Imported, but something looks off (e.g. event and course distances differ). */
  warning?: string;
}

/** Mirror of race_core::PlannerOutput. W′ (`wp`) in kJ, sim W values in J. */
export interface PlannerOutput {
  plan: Plan;
  route: Route;
  sim: SimResult;
  zones: Zone[];
  attacks: PlannedAttack[];
  sprint: SprintPick;
  startP: number;
  suggestedAttacks: AttackInput[];
  cp: number;
  wp: number;
}

/** Live race state from Rust (`live::RaceView`). */
export interface RaceView {
  x: number;
  run: boolean;
  k: number;
  wFrac: number;
  msg: string;
  /** W′ follows your power from the app's screen (else the plan's) */ wLive: boolean;
  /** Screen reader status */ screen: string;
  /** Position follows the app's screen */ locked: boolean;
  /** The app being read, e.g. "Rouvy" */ app: string | null;
  /** Your power from the app's screen, W */ power: number | null;
  /** Group position, live pace, advice and modes */ coach: CoachView;
}
export type CoachMode = 'none' | 'sprint' | 'mine' | 'attack' | 'bridge';
export type TestMode = 'sprint' | 'mine' | 'attack' | 'bridge' | 'position';
/** Mirror of `race_core::coach::CoachView`. */
export interface CoachView {
  mode: CoachMode;
  target: number | null;
  unit: string;
  text: string;
  cadence: number | null;
  /** The group's live pace as the power you need, W */ needNow: number | null;
  groupPos: string;
  groupUnit: string;
  place: [number, number] | null;
  advice: { target: string; text: string } | null;
  /** Bridge: gap to the group ahead, m, and closing speed, m/s */ gap: number | null;
  closing: number | null;
  test: boolean;
  testPower: number | null;
}
export type RaceCmd =
  { cmd: 'toggle' } | { cmd: 'nudge'; m: number } | { cmd: 'set'; m: number } | { cmd: 'zero' } | { cmd: 'test'; mode: TestMode | null };
