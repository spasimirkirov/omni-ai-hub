import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fits, inParts, wallOf } from './library.ts';
import type { Shelf } from './types.ts';

const work = (path: string, at: number, width = 0, height = 0, given = false) => ({ path, at, width, height, given });
const shelf = (id: string, works: Shelf['works']): Shelf => ({ id, name: '', changed: 0, chat: false, works });

test('the wall has everything, the newest first, in its own shape', () => {
  const all = [shelf('a', [work('1.png', 1, 1216, 832), work('2.mp4', 4)]), shelf('b', [work('3.png', 3, 100, 5000), work('4.png', 2, 0, 0, true)])];
  assert.deepEqual(wallOf(all, []).map((w) => [w.path, w.of.id]), [['2.mp4', 'a'], ['3.png', 'b'], ['4.png', 'b'], ['1.png', 'a']]);
  assert.deepEqual(wallOf(all, []).map((w) => Math.round(w.ratio * 100)), [178, 50, 100, 146]);
  assert.deepEqual(wallOf(all, ['videos', 'given']).map((w) => w.path), ['2.mp4', '4.png']);
  assert.equal(fits(work('4.png', 2, 0, 0, true), ['pictures']), false);
  assert.deepEqual(inParts([1, 2, 3], (n) => (n % 2 ? 'odd' : 'even')), [['odd', [1, 3]], ['even', [2]]]);
});
