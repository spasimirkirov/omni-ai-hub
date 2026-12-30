import assert from 'node:assert/strict';
import test from 'node:test';
import { chosenOf, lorasFor } from './loraPick.ts';
import type { Lora, LorasView } from './types.ts';

const lora = (id: string, more: Partial<Lora> = {}): Lora => ({ id, for: 'zimage', on: false, strength: 1, words: '', adult: false, helper: false, ...more });
const view: LorasView = { loras: [lora('ink', { on: true, strength: 0.7 }), lora('hero'), lora('late', { adult: true }), lora('fast', { helper: true, on: true }), lora('other', { for: 'sdxl', on: true })],
  bases: [], adults: true, account: true, hidden: 0, folder: 'x', models: [['z_image', 'zimage'], ['anime', 'sdxl']] };

test('without a choice those that are on are used, and the request says nothing', () => {
  assert.deepEqual(chosenOf(view, 'comfyui/z_image', {}), { ink: 0.7 });
  assert.deepEqual(lorasFor(view, 'comfyui/z_image', {}, false), {});
  assert.deepEqual(lorasFor(null, 'openai/gpt-image', { zimage: {} }, false), {});
});

test('a choice goes with its own kind of model, and one that was deleted is left out', () => {
  const picks = { zimage: { hero: 0.5, late: 1, gone: 1 } };
  assert.deepEqual(lorasFor(view, 'comfyui/z_image', picks, false), { loras: [{ id: 'hero', strength: 0.5 }, { id: 'late', strength: 1 }] });
  assert.deepEqual(lorasFor(view, 'comfyui/z_image', picks, true), { loras: [{ id: 'hero', strength: 0.5 }] });
  assert.deepEqual(lorasFor(view, 'comfyui/anime', picks, false), {});
  assert.deepEqual(lorasFor(view, 'comfyui/z_image', { zimage: {} }, false), { loras: [] });
});
