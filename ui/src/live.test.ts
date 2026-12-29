import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { LogLine } from './live.ts';
import { addLogs, share, spark } from './live.ts';

const line = (id: number): LogLine => ({ id, t: 0, src: 'server', lvl: 'info', msg: `line ${id}` });

test('log lines are added once, and start over with the engine', () => {
  const have = addLogs([], { lines: [line(1), line(2)], last: 2 });
  assert.deepEqual(addLogs(have, { lines: [line(2), line(3)], last: 3 }).map((l) => l.id), [1, 2, 3]);
  assert.equal(addLogs(have, { lines: [], last: 2 }), have, 'nothing new draws nothing new');
  assert.deepEqual(addLogs(have, { lines: [], last: 1 }), [], 'it was started again: the next look brings its lines');
  assert.equal(addLogs(have, null), have);
  assert.equal(addLogs([], { lines: Array.from({ length: 900 }, (_, i) => line(i + 1)), last: 900 }).length, 500);
});

test('missing figures are a dash, and an empty chart is no error', () => {
  assert.deepEqual([share(null, 5), share(1, 0), share(1, 4)], ['–', '–', '25%']);
  assert.equal(spark([], 10, 10), '');
  assert.equal(spark([null, 5, 10], 10, 10), '0.0,10.0 5.0,5.0 10.0,0.0');
});
