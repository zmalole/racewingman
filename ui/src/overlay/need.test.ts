import { test } from 'node:test';
import assert from 'node:assert/strict';
import { topNeed } from './need.ts';
import type { Tactic } from '../shared/types';

const zone = (type: string, p?: number): Tactic => ({ x0: 0, x1: 2300, label: '', txt: '', color: '', type, p });

test('the Start zone shows the planned start power, even with a live group pace', () => {
  // 2026-12-17 race, 0.1 km: group pace read 128 W, the plan's start was 295 W.
  assert.deepEqual(topNeed(zone('start', 295), 128, 309), { w: 295, src: 'start plan' });
  assert.deepEqual(topNeed(zone('start', 295), null, 309), { w: 295, src: 'start plan' });
});

test('outside the Start zone the live group pace wins, else the plan', () => {
  assert.deepEqual(topNeed(zone('wheel'), 128, 200), { w: 128, src: 'group' });
  assert.deepEqual(topNeed(zone('wheel'), null, 200), { w: 200, src: 'plan' });
  assert.deepEqual(topNeed(null, null, 200), { w: 200, src: 'plan' });
});

test('a Start zone without a planned power (an older plan) behaves as before', () => {
  assert.deepEqual(topNeed(zone('start'), 128, 200), { w: 128, src: 'group' });
});
