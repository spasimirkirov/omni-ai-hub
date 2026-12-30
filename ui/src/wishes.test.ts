import assert from 'node:assert/strict';
import test from 'node:test';
import type { Lora, Takes } from './types.ts';
import { NOTHING, readWishes, shapeOf, stateOf, wanted, withPick } from './wishes.ts';

const lora = (id: string, more: Partial<Lora> = {}): Lora => ({ id, for: 'zimage', on: false, strength: 1, words: '', triggers: [], picture: false, adult: false, helper: false, ...more });
const takes = (more: Partial<Takes> = {}): Takes => ({ model: 'comfyui/z', service: 'images', sizes: { normal: { square: '1024x1024', wide: '1216x832' }, large: { square: '1536x1536', wide: '1824x1248' } }, n: 10, seed: true, negative_prompt: true, steps: { min: 1, max: 80, usual: 25 }, cfg: { min: 1, max: 15, usual: 4 }, loras: 'zimage', makes_new: true, from_picture: true, pictures: 0, ...more });
const all = [lora('ink', { on: true, strength: 0.7, triggers: ['ink style', 'black lines'] }), lora('late', { adult: true, on: true }), lora('fast', { helper: true, on: true }), lora('other', { for: 'sdxl', on: true })];

test('without a choice only the size is said, and the Hub uses the LoRAs that are on', () => {
  assert.deepEqual(wanted(takes(), NOTHING, all, false), { size: '1024x1024' });
  assert.deepEqual(wanted(takes(), NOTHING, all, true), {}, 'a changed picture keeps its size');
});

test('only what the model takes goes into the request', () => {
  const wishes = { ...NOTHING, shape: 'wide', scale: 'large', n: 4, seed: 7, negative: 'text', seconds: 9, steps: { 'comfyui/z': 30, 'comfyui/x': 5 }, cfg: { 'comfyui/z': 6 } };
  assert.deepEqual(wanted(takes(), wishes, [], false), { size: '1824x1248', n: 4, seed: 7, steps: 30, cfg: 6, negative_prompt: 'text' });
  assert.deepEqual(wanted(takes({ model: 'openai/i', seed: false, negative_prompt: false, steps: undefined, cfg: undefined, loras: undefined, n: 2, sizes: {} }), wishes, all, false), { n: 2 });
  assert.deepEqual(wanted(takes({ service: 'video', n: 1, seconds: { min: 1, max: 5, usual: 3 }, sizes: { normal: { wide: '832x480', tall: '480x832' } }, steps: undefined, cfg: undefined }), { ...wishes, shape: '' }, [], true, { size: '700x1300' }), { size: '480x832', seed: 7, negative_prompt: 'text', seconds: 5 });
});

test('what the chat model asks for stays where the user chose nothing', () => {
  assert.deepEqual(wanted(takes(), { ...NOTHING, scale: 'large' }, [], false, { size: '1216x832', negative_prompt: 'cars' }), { size: '1824x1248', negative_prompt: 'cars' });
  assert.deepEqual(wanted(takes(), { ...NOTHING, shape: 'square', negative: 'text' }, [], false, { size: '1344x768', negative_prompt: 'cars' }), { size: '1024x1024', negative_prompt: 'text, cars' });
  assert.deepEqual([shapeOf('1344x768'), shapeOf('768x1344'), shapeOf('832x1216'), shapeOf('')], ['very_wide', 'very_tall', 'tall', '']);
});

test('a LoRA goes with its strength and only the words that are on', () => {
  const ink = all[0]!;
  const off = withPick(NOTHING, ink, { off: ['black lines'] });
  assert.deepEqual(wanted(takes(), off, all, false).loras, [{ id: 'ink', strength: 0.7, words: ['ink style'] }, { id: 'late', strength: 1 }]);
  assert.deepEqual(wanted(takes(), off, all, true).loras, [{ id: 'ink', strength: 0.7, words: ['ink style'] }], 'never one for adults on a given picture');
  const none = withPick(withPick(off, ink, { on: false }), all[1]!, { on: false });
  assert.deepEqual(wanted(takes(), none, all, false).loras, []);
  assert.deepEqual(stateOf(ink, none), { on: false, strength: 0.7, off: ['black lines'] }, 'the rest is remembered');
});

test('broken memory is forgotten', () => {
  assert.deepEqual(readWishes('{"n":"4","shape":"wide","seed":"x"}'), { ...NOTHING, shape: 'wide' });
  assert.deepEqual([readWishes('nonsense'), readWishes(null), readWishes('null')], [NOTHING, NOTHING, NOTHING]);
});
