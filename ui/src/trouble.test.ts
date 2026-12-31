import assert from 'node:assert/strict';
import test from 'node:test';
import { toSearch, trouble } from './trouble.ts';

test('a failure is never told as done, and only what is not clear is searched for', () => {
  const raw = trouble('picture', 'ComfyUI failed in KSampler: mat1 and mat2 shapes cannot be multiplied', 'web_search__find');
  assert.equal(raw.failed, true);
  assert.match(raw.text, /^FAILED\. No picture was made/);
  assert.match(raw.text, /web_search__find with the words "ComfyUI failed in KSampler: mat1/);
  assert.match(trouble('video', 'ComfyUI failed in KSampler: x').text, /do not guess/);
  const plain = trouble('picture', 'The graphics card has too little free memory for this picture.', 'web_search__find');
  assert.equal(plain.text.includes('web_search__find'), false);
  assert.equal(plain.trouble, 'The graphics card has too little free memory for this picture.');
});

test('no folder of the user is searched for', () => {
  const said = toSearch('ComfyUI failed in Load: no file C:\\Users\\anna maria\\ComfyUI\\models\\vae.safetensors');
  assert.equal(said, 'ComfyUI failed in Load: no file vae.safetensors');
  assert.equal(toSearch('cannot open /home/anna/models/a.pt'), 'ComfyUI cannot open a.pt');
});
