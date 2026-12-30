import assert from 'node:assert/strict';
import test from 'node:test';
import { addedText } from './addLoras.ts';

const bases: [string, string][] = [['sdxl', 'Stable Diffusion XL'], ['z-image', 'Z-Image'], ['', 'Not known']];

test('after adding a LoRA the user reads where it is', () => {
  assert.match(addedText([{ id: 'ink', for: 'sdxl' }], 'sdxl', bases), /^Added: ink\. Turn it on/);
  assert.match(addedText([{ id: 'ink', for: 'z-image' }], 'sdxl', bases), /ink is for Z-Image, as its file says/);
  assert.match(addedText([{ id: 'ink', for: '' }], '', bases), /cannot tell which model ink is for/);
  assert.match(addedText([{ id: 'ink', for: 'z-image' }], '', bases), /^Added: ink\. Turn it on/);
});
