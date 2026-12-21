import { test } from 'node:test';
import assert from 'node:assert/strict';
import { migrate, OLD_BUILTIN_ROUTE, type Saved } from './migrate.ts';

const save = (more: Partial<Saved> = {}): Saved => ({
  pack: 3.4,
  aggr: 1,
  laps: 1,
  draft: true,
  mass: 68,
  bike: 8,
  cp: 280,
  wp: 18,
  cda: 0.3,
  startD: 0,
  mmp: { '60': 400 },
  routeSrc: 'My route',
  routeAlt: [1, 2, 3],
  attacks: [],
  ...more,
});

test('a current save keeps hand-entered CP and W′ when there are no rides', () => {
  const s = migrate(save(), {}, false);
  assert.equal(s.cp, 280);
  assert.equal(s.wp, 18);
});

test('a legacy save with no rides drops CP and W′ (they came from the old passport)', () => {
  const s = migrate(save({ mmpSrc: 'passport', rides: 3 }), {}, false);
  assert.equal(s.cp, null);
  assert.equal(s.wp, null);
});

test('a legacy save with rides keeps CP and W′', () => {
  const s = migrate(save({ mmpSrc: 'passport' }), {}, true);
  assert.equal(s.cp, 280);
});

test('legacy label fields are removed and the curve comes from the profile', () => {
  const s = migrate(save({ mmpSrc: 'passport', rides: 3 }), { '5': 900 }, true) as Saved;
  assert.ok(!('mmpSrc' in s) && !('rides' in s));
  assert.deepEqual(s.mmp, { '5': 900 });
});

test('the old built-in route is cleared, any other route is kept', () => {
  assert.deepEqual(
    [migrate(save({ routeSrc: OLD_BUILTIN_ROUTE }), {}, true)].map((s) => [s.routeSrc, s.routeAlt]),
    [['', []]],
  );
  assert.equal(migrate(save(), {}, true).routeSrc, 'My route');
});
