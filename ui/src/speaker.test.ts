import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Reader, Speaker } from './speaker.ts';

const later = () => new Promise((r) => setTimeout(r, 1));

test('sentences are played in order, also when a later one is made sooner', async () => {
  const played: string[] = [];
  const speaker = new Speaker(async (text) => { await new Promise((r) => setTimeout(r, text === 'one' ? 15 : 1)); return text; }, async (sound) => { played.push(sound); });
  speaker.say('one'); speaker.say('two'); speaker.say('three');
  await speaker.quiet();
  assert.deepEqual(played, ['one', 'two', 'three']);
});

test('only two are made ahead', async () => {
  const made: string[] = [];
  let go = () => {};
  const speaker = new Speaker(async (text) => { made.push(text); return text; }, () => new Promise<void>((r) => { go = r; }));
  for (const t of ['a', 'b', 'c', 'd', 'e']) speaker.say(t);
  await later();
  assert.deepEqual(made, ['a', 'b', 'c']);
  go();
  await later();
  assert.deepEqual(made, ['a', 'b', 'c', 'd']);
  speaker.stop();
});

test('stop drops the rest and ends the sound that is playing', async () => {
  const played: string[] = [];
  let ended = false;
  const speaker = new Speaker(async (text) => text, (sound, signal) => new Promise<void>((r) => { played.push(sound); signal.addEventListener('abort', () => { ended = true; r(); }); }));
  speaker.say('a'); speaker.say('b');
  await later();
  speaker.stop();
  await speaker.quiet();
  assert.deepEqual([played, ended], [['a'], true]);
});

test('a sentence that cannot be made is told once and does not stop the others', async () => {
  const played: string[] = [];
  const errors: unknown[] = [];
  const speaker = new Speaker(async (text) => { if (text === 'bad') throw new Error('no'); return text; }, async (s) => { played.push(s); }, (e) => errors.push(e));
  speaker.say('bad'); speaker.say('bad'); speaker.say('good');
  await speaker.quiet();
  assert.deepEqual([played, errors.length], [['good'], 1]);
});

test('an answer is read sentence by sentence while it grows', () => {
  const said: string[] = [];
  const reader = new Reader((s) => said.push(s));
  reader.take(1, 'Hello the');
  reader.take(1, 'Hello there. How are');
  reader.take(1, 'Hello there. How are');
  assert.deepEqual(said, ['Hello there.']);
  reader.take(3, 'I looked');
  assert.deepEqual(said, ['Hello there.', 'How are'], 'what an answer before a tool ended with is not lost');
  reader.end();
  reader.end();
  assert.deepEqual(said, ['Hello there.', 'How are', 'I looked']);
});
