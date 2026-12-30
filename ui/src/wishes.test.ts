import assert from 'node:assert/strict';
import test from 'node:test';
import type { Lora, Takes } from './types.ts';
import { NOTHING, planOf, planText, readWishes, shapeOf, stateOf, tooMuch, wanted, withPick } from './wishes.ts';

const lora = (id: string, more: Partial<Lora> = {}): Lora => ({ id, for: 'zimage', on: false, strength: 1, words: '', triggers: [], picture: false, new_only: false, helper: false, ...more });
const takes = (more: Partial<Takes> = {}): Takes => ({ model: 'comfyui/z', service: 'images', sizes: { normal: { square: '1024x1024', wide: '1216x832' }, large: { square: '1536x1536', wide: '1824x1248' } }, n: 10, seed: true, negative_prompt: true, steps: { min: 1, max: 80, usual: 25 }, cfg: { min: 1, max: 15, usual: 4 }, loras: 'zimage', makes_new: true, from_picture: true, pictures: 0, ...more });
const all = [lora('ink', { on: true, strength: 0.7, triggers: ['ink style', 'black lines'] }), lora('late', { new_only: true, on: true }), lora('fast', { helper: true, on: true }), lora('other', { for: 'sdxl', on: true })];

test('without a choice only the size is said, and the Hub uses the LoRAs that are on', () => {
  assert.deepEqual(wanted(takes(), NOTHING, all, false), { size: '1024x1024' });
  assert.deepEqual(wanted(takes(), NOTHING, all, true), {}, 'a changed picture keeps its size');
});

const film = (more: Partial<Takes> = {}) => takes({ service: 'video', n: 1, loras: undefined, cfg: undefined, steps: { min: 1, max: 80, usual: 30 }, seconds: { min: 1, max: 5, usual: 3 }, fps: { min: 8, max: 30, usual: 16 }, most_frames: 81, best: { size: '832x480', seconds: 5 }, sizes: { normal: { wide: '832x480', tall: '480x832', square: '640x640' }, large: { wide: '1280x704', tall: '704x1280', square: '960x960' } }, ...more });

test('only what the model takes goes into the request', () => {
  const wishes = { ...NOTHING, preset: 'wide', scale: 'large', n: 4, seed: 7, negative: 'text', steps: { 'comfyui/z': 30 } };
  assert.deepEqual(wanted(takes(), wishes, [], false), { size: '1824x1248', steps: 33, n: 4, seed: 7, negative_prompt: 'text' }, 'High takes some more steps');
  assert.deepEqual(wanted(takes({ model: 'openai/i', seed: false, negative_prompt: false, steps: undefined, cfg: undefined, loras: undefined, n: 2, sizes: {} }), wishes, all, false), { n: 2 });
  assert.equal(wanted(takes({ steps: { min: 1, max: 30, usual: 4 } }), { ...NOTHING, scale: 'small' }, [], false).steps, undefined, 'four steps stay four');
});

test('Custom sets everything, and only while it is chosen', () => {
  const own = { ...NOTHING, preset: 'custom', custom: { width: 1024, height: 640 }, steps: { 'comfyui/z': 30, 'comfyui/x': 5 }, cfg: { 'comfyui/z': 6 } };
  assert.deepEqual(wanted(takes(), own, [], false), { size: '1024x640', steps: 30, cfg: 6 });
  assert.deepEqual(wanted(takes(), { ...own, preset: 'square' }, [], false), { size: '1024x1024' });
  assert.deepEqual(wanted(film(), { ...own, custom: { fps: 24, seconds: 9 } }, [], false), { size: '832x480', seconds: 5, fps: 24, steps: 30 });
});

test('the presets of a video keep to what the model is made for', () => {
  const of = (preset: string, like = '', t = film()) => planText(t, planOf(t, { ...NOTHING, preset }, like), true);
  assert.deepEqual(['', 'clip', 'test', 'phone', 'wide', 'best'].map((p) => of(p)), ['832 × 480 · 3 s', '640 × 384 · 2 s', '832 × 480 · 2 s', '480 × 832 · 5 s', '832 × 480 · 5 s', '832 × 480 · 5 s']);
  assert.equal(of('best', '768x1024', film({ best: { size: '1280x720', seconds: 5 } })), '704 × 1280 · 5 s');
  assert.equal(of('clip', '768x1024'), '416 × 576 · 2 s');
  const huge = planOf(film(), { ...NOTHING, preset: 'custom', custom: { width: 704, height: 1280, fps: 27, seconds: 5 } });
  assert.match(tooMuch(film(), huge), /made for 832 × 480 and 5 s/);
  assert.equal(planText(film(), huge), '704 × 1280 · 3 s · 27 fps · 30 steps', '81 pictures are over sooner');
  assert.equal(tooMuch(film(), planOf(film(), { ...NOTHING, preset: 'wide' })), '');
});

test('a video from a picture gets its shape from the Hub, unless one was chosen', () => {
  assert.deepEqual(wanted(film(), NOTHING, [], true), { seconds: 3 });
  assert.deepEqual(wanted(film(), { ...NOTHING, preset: 'clip' }, [], true), { quick: true });
  assert.deepEqual(wanted(film(), { ...NOTHING, preset: 'phone' }, [], true), { size: '480x832', seconds: 5 });
  assert.deepEqual(wanted(film(), NOTHING, [], true, { size: '700x1300', seconds: 4 }), { size: '480x832' }, 'the chat model asked for four');
});

test('what the chat model asks for stays where the user chose nothing', () => {
  assert.deepEqual(wanted(takes(), { ...NOTHING, scale: 'large' }, [], false, { size: '1216x832', negative_prompt: 'cars' }), { size: '1824x1248', steps: 33, negative_prompt: 'cars' });
  assert.deepEqual(wanted(takes(), { ...NOTHING, preset: 'square', negative: 'text' }, [], false, { size: '1344x768', negative_prompt: 'cars' }), { size: '1024x1024', negative_prompt: 'text, cars' });
  assert.deepEqual([shapeOf('1344x768'), shapeOf('768x1344'), shapeOf('832x1216'), shapeOf('896x1152'), shapeOf('')], ['very_wide', 'very_tall', 'tall', 'portrait', '']);
});

test('a LoRA goes with its strength and only the words that are on', () => {
  const ink = all[0]!;
  const off = withPick(NOTHING, ink, { off: ['black lines'] });
  assert.deepEqual(wanted(takes(), off, all, false).loras, [{ id: 'ink', strength: 0.7, words: ['ink style'] }, { id: 'late', strength: 1 }]);
  assert.deepEqual(wanted(takes(), off, all, true).loras, [{ id: 'ink', strength: 0.7, words: ['ink style'] }], 'never one for new pictures only on a given picture');
  const none = withPick(withPick(off, ink, { on: false }), all[1]!, { on: false });
  assert.deepEqual(wanted(takes(), none, all, false).loras, []);
  assert.deepEqual(stateOf(ink, none), { on: false, strength: 0.7, off: ['black lines'] }, 'the rest is remembered');
});

test('broken memory is forgotten', () => {
  assert.deepEqual(readWishes('{"n":"4","shape":"wide","seed":"x"}'), { ...NOTHING, preset: 'wide' }, 'an older one called it shape');
  assert.deepEqual([readWishes('nonsense'), readWishes(null), readWishes('null')], [NOTHING, NOTHING, NOTHING]);
});
