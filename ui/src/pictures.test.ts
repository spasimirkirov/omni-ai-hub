import assert from 'node:assert/strict';
import test from 'node:test';
import { filmSize, usePictures } from './pictures.ts';
import type { World } from './pictures.ts';
import type { ComfyView } from './types.ts';

const set = (id: string, more: object = {}) => ({ id, model: `${id}-file`, name: id, good_for: 'Photos.', changes: true, license: 'MIT', page: '', size: 2 ** 33, missing: 2 ** 33, fit: 'fits', ...more });
function world(more: Partial<World> = {}, folder = 'D:\\ComfyUI') {
  const done: unknown[] = [];
  const w: World = {
    view: async () => ({ folder, sets: [set('fox'), set('huge', { fit: 'too_big' }), set('here', { missing: 0 })] }) as unknown as ComfyView,
    readyFilms: async () => [{ id: 'comfyui/wan', local: true }, { id: 'far/film', local: false }], look: async () => ({ name: 'x.safetensors', repo: 'me/x', page: '', kind: 'Stable Diffusion XL', license: 'mit', size: 2 ** 33, fit: 'fits' }), getAddress: async (a) => { done.push(a); return 'comfyui/x'; }, film: async (body) => { done.push(body); return ['v.mp4']; },
    ready: async () => [{ id: 'comfyui/here-file', local: true }, { id: 'openai/gpt-image', local: false }],
    allow: async (title, text) => { done.push([title, text]); return true; }, get: async (id) => { done.push(id); return `comfyui/${id}-file`; },
    make: async (body, change) => { done.push([body, change]); return ['a.png']; }, attached: () => [], last: async () => ['data:last'], see: async (paths) => paths.map((p) => `data:${p}`), ...more,
  };
  return { w, done };
}

test('the model hears what is ready and what it can get', async () => {
  const said = JSON.parse((await usePictures('picture_models', {}, world().w)).text);
  assert.deepEqual(said.ready.map((r: { model: string }) => r.model), ['comfyui/here-file', 'openai/gpt-image']);
  assert.deepEqual(said.downloads.map((d: { id: string; on_this_computer: string }) => [d.id, d.on_this_computer]), [['fox', 'fits'], ['huge', 'too big']]);
});

test('without a ComfyUI the user is told where to choose it', async () => {
  assert.match(JSON.parse((await usePictures('picture_models', {}, world({}, '').w)).text).note, /Providers/);
  for (const [name, input] of [['download_picture_model', { id: 'fox' }], ['download_from_address', { address: 'https://a' }]] as const) {
    const { w, done } = world({}, '');
    assert.match((await usePictures(name, input, w)).text, /choose their ComfyUI/);
    assert.deepEqual(done, []);
  }
});

test('nothing is downloaded without a yes', async () => {
  const yes = world();
  assert.match((await usePictures('download_picture_model', { id: 'fox' }, yes.w)).text, /comfyui\/fox-file/);
  assert.match(String((yes.done[0] as string[])[1]), /8(\.0)? GB from Hugging Face.*Licence: MIT/);
  const no = world({ allow: async () => false });
  assert.equal((await usePictures('download_picture_model', { id: 'fox' }, no.w)).failed, true);
  assert.deepEqual(no.done, []);
  for (const id of ['huge', 'other']) assert.equal((await usePictures('download_picture_model', { id }, world().w)).failed, true);
});

test('a picture is made here without asking, online only after a yes', async () => {
  const here = world();
  assert.deepEqual((await usePictures('make_picture', { prompt: 'a fox', shape: 'wide' }, here.w)).made, ['a.png']);
  assert.deepEqual(here.done, [[{ model: 'comfyui/here-file', prompt: 'a fox', size: '1216x832' }, false]]);
  const online = world({ allow: async () => false });
  assert.equal((await usePictures('make_picture', { prompt: 'a fox', model: 'openai/gpt-image' }, online.w)).failed, true);
  assert.match((await usePictures('make_picture', { prompt: 'x', model: 'made-up' }, world().w)).text, /not ready/);
});

test('a change says only what changes, and the rest is kept', async () => {
  const last = world();
  await usePictures('change_picture', { change: 'Make the hair red.' }, last.w);
  assert.deepEqual(last.done, [[{ model: 'comfyui/here-file', prompt: 'Make the hair red. Keep everything else exactly as it is in the picture.', images: [{ image_url: 'data:last' }] }, true]]);
  const sent = world({ attached: () => ['data:sent'] });
  await usePictures('change_picture', { change: 'a blue sky', picture: 'attached' }, sent.w);
  assert.deepEqual((sent.done[0] as [{ images: unknown }])[0].images, [{ image_url: 'data:sent' }]);
  // It names the wrong one, but there is only one it can mean.
  const other = world({ attached: () => ['data:sent'], last: async () => [] });
  await usePictures('change_picture', { change: 'a blue sky' }, other.w);
  assert.deepEqual((other.done[0] as [{ images: unknown }])[0].images, [{ image_url: 'data:sent' }]);
  assert.match((await usePictures('change_picture', { change: 'a blue sky' }, world({ last: async () => [] }).w)).text, /make_picture/);
  assert.equal((await usePictures('change_picture', {}, world().w)).failed, true);
});

test('a new picture never fails because it names one to change', async () => {
  const { w, done } = world({ last: async () => [] });
  assert.deepEqual((await usePictures('make_picture', { prompt: 'a fox', change: 'last' }, w)).made, ['a.png']);
  assert.equal((done[0] as [unknown, boolean])[1], false);
});

test('a model that sees looks at what was made, another one is told that it does not', async () => {
  const sees = await usePictures('change_picture', { change: 'red hair' }, world().w);
  assert.deepEqual([sees.look, sees.shown], [['data:a.png'], 1]);
  assert.match(sees.text, /look/i);
  const blind = await usePictures('make_picture', { prompt: 'a fox' }, world({ see: async () => [] }).w);
  assert.equal(blind.look, undefined);
  assert.match(blind.text, /cannot see/);
});

test('a video is made here from a picture, online only from words and after a yes', async () => {
  const here = world();
  assert.deepEqual((await usePictures('make_video', { prompt: 'it runs', start: 'last', seconds: 60, shape: 'tall' }, here.w)).made, ['v.mp4']);
  assert.deepEqual(here.done, [{ model: 'comfyui/wan', prompt: 'it runs', size: '704x1280', seconds: 10, image: 'data:last' }]);
  const online = world();
  await usePictures('make_video', { prompt: 'it runs', model: 'far/film' }, online.w);
  assert.match(String((online.done[0] as string[])[1]), /a few dollars/);
  assert.deepEqual(online.done[1], { model: 'far/film', prompt: 'it runs' });
  assert.equal((await usePictures('make_video', { prompt: 'it runs', model: 'far/film', start: 'last' }, world().w)).failed, true);
  assert.match((await usePictures('make_video', { prompt: 'x' }, world({ readyFilms: async () => [] }).w)).text, /No model for videos/);
});

test('a model by its address is always asked for, and said to be unchecked', async () => {
  const yes = world();
  assert.match((await usePictures('download_from_address', { address: 'https://a' }, yes.w)).text, /comfyui\/x/);
  assert.match(String((yes.done[0] as string[])[1]), /from me\/x .*mit.*has not checked/s);
  const no = world({ allow: async () => false });
  assert.equal((await usePictures('download_from_address', { address: 'https://a' }, no.w)).failed, true);
  assert.deepEqual(no.done, []);
});

test('a video keeps the shape of its first picture', () => {
  assert.deepEqual([filmSize('comfyui/wan2.2_i2v_high_noise_14B', 1920, 1080), filmSize('comfyui/wan2.2_ti2v_5B', 1080, 1920), filmSize('x-14b', 1000, 1000)], ['832x480', '704x1280', '640x640']);
});
