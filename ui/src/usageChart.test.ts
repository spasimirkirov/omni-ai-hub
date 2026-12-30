import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { UsagePart } from './types.ts';
import { columns, dollars, OTHERS, ticks, whoIsShown } from './usageChart.ts';

const part = (at: string, name: string, requests: number, cost_nano = 0): UsagePart => ({ at, name, requests, errors: 0, input: 0, output: 0, cost_nano, unknown: 0 });

test('each column says who used how much', () => {
  const parts = [part('1', 'a', 3), part('1', 'b', 1), part('3', 'a', 2)];
  const who = whoIsShown(parts);
  assert.deepEqual(who, ['a', 'b']);
  assert.deepEqual(columns(['1', '2', '3'], 1, parts, who, 'requests').map((c) => [c.values, c.sum]), [[[3, 1], 4], [[0, 0], 0], [[2, 0], 2]]);
  // Two times in a column: the first one is the short one.
  assert.deepEqual(columns(['1', '2', '3'], 2, parts, who, 'requests').map((c) => [c.from, c.sum]), [['1', 4], ['2', 2]]);
});

test('too many are put together, and nothing is lost', () => {
  const parts = Array.from({ length: 12 }, (_, i) => part('1', `m${i}`, 20 - i));
  const who = whoIsShown(parts);
  assert.deepEqual([who.length, who.at(-1)], [8, OTHERS]);
  assert.equal(columns(['1'], 1, parts, who, 'requests')[0]!.sum, parts.reduce((n, p) => n + p.requests, 0));
});

test('the side has round numbers that reach over the highest column', () => {
  assert.deepEqual(ticks(0, true), [0, 1]);
  assert.deepEqual(ticks(3, true), [0, 1, 2, 3]);
  assert.deepEqual(ticks(87, true), [0, 25, 50, 75, 100]);
  assert.deepEqual(ticks(2, true), [0, 1, 2]);
  for (const most of [1, 7, 23, 999, 1234567]) assert.ok(ticks(most, true).at(-1)! >= most && ticks(most, true).length <= 6);
  assert.deepEqual([0, 5e6, 1e7].map((n) => dollars(n, 5e6)), ['$0', '$0.005', '$0.010']);
  assert.deepEqual([2.5e8, 5e8].map((n) => dollars(n, 2.5e8)), ['$0.25', '$0.50']);
  assert.equal(dollars(2e10, 1e10), '$20');
});
