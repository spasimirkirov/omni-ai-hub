import assert from 'node:assert/strict';
import test from 'node:test';
import { keepPlace, numbers, placeOf, read, START } from './pages.ts';

test('a batch is a few pages, and the next one is known by its first', () => {
  const one = read(START, 60, 'b');
  assert.deepEqual(one, { steps: [['', 0], ['', 1], ['', 2], ['b', 0]], at: 0 });
  const two = read({ ...one, at: 3 }, 30, '');
  assert.deepEqual(two, { steps: [['', 0], ['', 1], ['', 2], ['b', 0], ['b', 1]], at: 3 });
  // Back to the first: what is known after it stays.
  assert.deepEqual(read({ ...two, at: 1 }, 60, 'b'), { ...two, at: 1 });
  // The site changed: fewer in the batch, another one after it.
  assert.deepEqual(read({ ...two, at: 2 }, 20, 'c'), { steps: [['', 0], ['c', 0]], at: 0 });
  assert.deepEqual(read(START, 0, ''), START);
});

test('the row of numbers is short, and a gap of one is filled', () => {
  assert.deepEqual(numbers(0, 1), [1]);
  assert.deepEqual(numbers(0, 4), [1, 2, 3, 4]);
  assert.deepEqual(numbers(9, 20), [1, 0, 9, 10, 11, 0, 20]);
});

test('the page of a search is there the next time', () => {
  const kept = new Map<string, string>();
  const store = { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) };
  assert.equal(placeOf('ink', store), START);
  const place = { ...read(START, 60, 'b'), at: 2 };
  keepPlace('ink', place, store);
  for (let i = 0; i < 29; i++) keepPlace(`other ${i}`, START, store);
  assert.deepEqual(placeOf('ink', store), place);
  keepPlace('one more', START, store);
  assert.equal(placeOf('ink', store), START);
  kept.set('lora-pages', '{broken');
  assert.equal(placeOf('ink', store), START);
});
