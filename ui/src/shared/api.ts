import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  Plan,
  PlannerInputs,
  PlannerOutput,
  AddResult,
  ProfileView,
  RaceCmd,
  RoutesAddResult,
  RoutesView,
  SelectedRoute,
  RaceView,
} from './types';

export const getPlan = () => invoke<Plan | null>('get_plan');
export const setPlan = (plan: Plan) => invoke<void>('set_plan', { plan });
export const onPlanChanged = (f: (p: Plan) => void): Promise<UnlistenFn> => listen<Plan>('plan:changed', (e) => f(e.payload));

export const defaultInputs = () => invoke<PlannerInputs>('default_inputs');
export const simulate = (inputs: PlannerInputs) => invoke<PlannerOutput>('simulate', { inputs });

export const profileGet = () => invoke<ProfileView>('profile_get');
export const profileAdd = (files: [string, number[]][]) => invoke<AddResult>('profile_add', { files });
export const profileRemove = (id: string) => invoke<ProfileView>('profile_remove', { id });
export const profileClear = () => invoke<ProfileView>('profile_clear');
export const onProfile = (f: (p: ProfileView) => void): Promise<UnlistenFn> => listen<ProfileView>('profile:changed', (e) => f(e.payload));
export const openProfile = () => invoke<void>('open_profile');

export const routesGet = () => invoke<RoutesView>('routes_get');
export const routeSelected = () => invoke<SelectedRoute | null>('route_selected');
export const routesAdd = (files: [string, number[]][]) => invoke<RoutesAddResult>('routes_add', { files });
export const routesClear = () => invoke<RoutesView>('routes_clear');
export const routesPaste = (name: string, text: string) => invoke<RoutesAddResult>('routes_paste', { name, text });
export const routesFetch = (name: string, url: string) => invoke<RoutesAddResult>('routes_fetch', { name, url });
export const routesAdopt = (name: string, alt: number[]) => invoke<SelectedRoute>('routes_adopt', { name, alt });
export const routesSelect = (id: string) => invoke<RoutesView>('routes_select', { id });
export const routesRemove = (id: string) => invoke<RoutesView>('routes_remove', { id });
export const onRoutes = (f: (v: RoutesView) => void): Promise<UnlistenFn> => listen<RoutesView>('routes:changed', (e) => f(e.payload));
export const onRouteSelected = (f: (r: SelectedRoute | null) => void): Promise<UnlistenFn> =>
  listen<SelectedRoute | null>('route:selected', (e) => f(e.payload));
export const openRoutes = () => invoke<void>('open_routes');

export const raceGet = () => invoke<RaceView>('race_get');
export const raceCmd = (cmd: RaceCmd) => invoke<RaceView>('race_cmd', { cmd });
export const onRace = (f: (r: RaceView) => void): Promise<UnlistenFn> => listen<RaceView>('race:update', (e) => f(e.payload));

export type ZoomDir = 'in' | 'out' | 'reset';
export const overlayZoom = (dir: ZoomDir) => invoke<number>('overlay_zoom', { dir });
export const overlayZoomGet = () => invoke<number>('overlay_zoom_get');
export const onZoom = (f: (z: number) => void): Promise<UnlistenFn> => listen<number>('overlay:zoom', (e) => f(e.payload));

export const openPlanner = () => invoke<void>('open_planner');
export const openOverlay = () => invoke<void>('open_overlay');
export const closeOverlay = () => invoke<void>('close_overlay');
export const quitApp = () => invoke<void>('quit_app');
