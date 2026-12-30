import assert from 'node:assert/strict';
import { test } from 'node:test';
import { byDay, goingOn, left, speed } from './downloads.ts';
import type { Download } from './types.ts';

const one = (more: Partial<Download>): Download => ({ id: 1, at: 0, ended: null, name: 'a', key: '', kind: 'model', from: '', folder: '', done: 0, size: 0, state: 'done', problem: '', note: '', waiting: false, can_stop: false, ...more });

test('the menu tells how far all downloads are together', () => {
  assert.equal(goingOn([one({ size: 10, done: 10 })]), '');
  assert.equal(goingOn([one({ state: 'now' })]), '…');
  assert.equal(goingOn([one({ state: 'now', size: 100, done: 50 }), one({ state: 'now', size: 300, done: 50 }), one({ state: 'now' })]), '25%');
  assert.equal(goingOn([one({ state: 'now', size: 10, done: 10, note: 'Getting the libraries' })]), '…');
});

test('the speed is known after a moment, and with it how long it takes', () => {
  assert.equal(speed([{ at: 0, done: 0 }, { at: 1000, done: 500 }]), null);
  assert.equal(speed([{ at: 0, done: 100 }, { at: 2000, done: 4100 }]), 2000);
  assert.equal(left(20_000), 'less than a minute left');
  assert.equal(left(125 * 60_000), '2 h 5 min left');
});

test('the history is cut by days', () => {
  const now = new Date(2026, 11, 30, 15).getTime();
  const at = (d: number, h: number) => one({ at: new Date(2026, 11, d, h).getTime() });
  assert.deepEqual(byDay([at(30, 14), at(30, 1), at(29, 23), at(12, 5)], now).map(([name, list]) => [name, list.length]), [['Today', 2], ['Yesterday', 1], ['December 12', 1]]);
});
