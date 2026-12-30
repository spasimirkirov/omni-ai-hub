import assert from 'node:assert/strict';
import test from 'node:test';
import { choosing, isMeant, pickedFrom, PICTURE_TOOLS, pictureOf, usePictures, whatIsHere } from './pictures.ts';
import type { World } from './pictures.ts';
import type { ComfyView, Lora } from './types.ts';

const set = (id: string, more: object = {}) => ({ id, model: `${id}-file`, name: id, good_for: 'Photos.', changes: true, license: 'MIT', page: '', size: 2 ** 33, missing: 2 ** 33, fit: 'fits', ...more });
function world(more: Partial<World> = {}, folder = 'D:\\ComfyUI') {
  const done: unknown[] = [];
  const w: World = {
    view: async () => ({ folder, sets: [set('fox'), set('huge', { fit: 'too_big' }), set('here', { missing: 0 })] }) as unknown as ComfyView,
    readyFilms: async () => [{ id: 'comfyui/wan', local: true }, { id: 'far/film', local: false }], look: async () => ({ name: 'x.safetensors', repo: 'me/x', page: '', kind: 'Stable Diffusion XL', license: 'mit', size: 2 ** 33, fit: 'fits' }), getAddress: async (a) => { done.push(a); return 'comfyui/x'; }, film: async (body) => { done.push(body); return ['v.mp4']; },
    ready: async () => [{ id: 'comfyui/here-file', local: true }, { id: 'openai/gpt-image', local: false }],
    allow: async (title, text) => { done.push([title, text]); return true; }, get: async (id) => { done.push(id); return `comfyui/${id}-file`; },
    makesNew: async () => true, make: async (body, change) => { done.push([body, change]); return ['a.png']; }, picture: async (which) => [which === 'original' ? 'data:first' : 'data:last'], meant: () => true, see: async (paths) => paths.map((p) => `data:${p}`), ...more,
  };
  return { w, done };
}

const lora = (id: string, of: string, more: Partial<Lora> = {}): Lora => ({ id, for: of, on: false, strength: 1, words: '', about: '', triggers: [], picture: false, adult: false, helper: false, ...more });
const INK = [lora('ink', 'z', { about: 'Ink drawings', triggers: ['ink style', 'red ink'] }), lora('late', 'z', { adult: true, on: true }), lora('walk', 'wan')];

test('a chat model reads what is here, and which are only for adults', () => {
  const said = whatIsHere([{ id: 'c/z', film: false, for: 'z', good_for: 'photos' }, { id: 'c/z2', film: false, for: 'z', good_for: '' }, { id: 'c/wan', film: true, for: 'wan', good_for: 'videos' }], INK);
  assert.match(said, /c\/z \(pictures, the usual one\): photos\n {2}- LoRA ink: Ink drawings \[trigger words: ink style, red ink\]\n.*late.*\n- c\/z2 \(pictures\)\. Takes the same/);
  assert.match(said, /c\/wan \(videos, the usual one\): videos\n {2}- LoRA walk/);
  assert.match(said, /LoRA late \(always on\) \(adults only/);
  assert.equal(whatIsHere([], INK), '');
  assert.deepEqual(pickedFrom(['INK', 'nothing'], 'A fox, Ink style', INK), [{ id: 'ink', words: ['ink style'] }]);
  assert.deepEqual(pickedFrom([{ name: 'ink' }], 'A fox', INK), [{ id: 'ink' }]);
  const [make] = choosing(PICTURE_TOOLS).filter((t) => t.function.name === 'make_picture');
  assert.ok('loras' in (make!.function.parameters as { properties: object }).properties);
});

test('a LoRA brings the model it works with, and goes with no other', async () => {
  const kinds: Record<string, string> = { 'c/z': 'z', 'c/other': 'o' };
  const more = { ready: async () => [{ id: 'c/other', local: true }, { id: 'c/z', local: true }], loras: INK, kindOf: (id: string) => kinds[id] };
  const { w, done } = world(more);
  await usePictures('make_picture', { prompt: 'A fox, ink style', loras: ['ink'] }, w);
  assert.deepEqual((done[0] as [{ model: string; loras: unknown }])[0].model, 'c/z');
  assert.deepEqual((done[0] as [{ loras: unknown }])[0].loras, [{ id: 'ink', words: ['ink style'] }]);
  await usePictures('make_picture', { prompt: 'A fox', loras: ['ink'], model: 'c/other' }, w);
  assert.ok(!('loras' in (done[1] as [object])[0]));
});

test('a LoRA goes on a change too, with a model that can change pictures', async () => {
  const kinds: Record<string, string> = { 'c/other': 'q', 'c/new': 'z', 'c/edit': 'z' };
  const { w, done } = world({ ready: async () => Object.keys(kinds).map((id) => ({ id, local: true })), loras: INK, kindOf: (id: string) => kinds[id], takesPicture: async (id: string) => id !== 'c/new', picture: async () => ['data:x'] });
  await usePictures('change_picture', { change: 'Make it a drawing, ink style', loras: ['ink'] }, w);
  const [body] = done[0] as [{ model: string; loras: unknown }];
  assert.deepEqual([body.model, body.loras], ['c/edit', [{ id: 'ink', words: ['ink style'] }]]);
  const said = await usePictures('change_picture', { change: 'Brighter', loras: ['late'], model: 'c/edit' }, w);
  assert.ok(!('loras' in (done[1] as [object])[0]) && /Without late/.test(said.text));
});

test('a LoRA for adults is used only when the user says yes', async () => {
  const late = lora('late', 'z', { adult: true });
  for (const yes of [true, false]) {
    const asked: string[] = [];
    const { w, done } = world({ loras: [late], allow: async (title) => { asked.push(title); return yes; } });
    await usePictures('make_picture', { prompt: 'words', loras: ['late'] }, w);
    assert.deepEqual([asked.length, 'loras' in (done[0] as [object])[0]], [1, yes]);
  }
  const { w, done } = world({ loras: [late], aimed: true, takesPicture: async () => true });
  await usePictures('make_picture', { prompt: 'words', loras: ['late'] }, w);
  assert.ok(done.length === 1 && !('loras' in (done[0] as [object])[0]), 'not on a given picture, and nothing is asked');
});

test('the picture the user has chosen is what is worked on', async () => {
  const { w, done } = world({ aimed: true, takesPicture: async () => true });
  await usePictures('make_picture', { prompt: 'the fox wears a hat' }, w);
  assert.deepEqual((done[0] as [{ images: unknown }, boolean])[0].images, [{ image_url: 'data:last' }]);
  await usePictures('make_video', { prompt: 'it runs' }, w);
  assert.equal((done[1] as { image: string }).image, 'data:last');
});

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
  const first = world();
  await usePictures('change_picture', { change: 'a blue sky', picture: 'original' }, first.w);
  assert.deepEqual((first.done[0] as [{ images: unknown }])[0].images, [{ image_url: 'data:first' }]);
  // Whatever else a model writes there means the newest one.
  const odd = world();
  await usePictures('change_picture', { change: 'a blue sky', picture: 'attached' }, odd.w);
  assert.deepEqual((odd.done[0] as [{ images: unknown }])[0].images, [{ image_url: 'data:last' }]);
  assert.match((await usePictures('change_picture', { change: 'a blue sky' }, world({ picture: async () => [] }).w)).text, /make_picture/);
  assert.equal((await usePictures('change_picture', {}, world().w)).failed, true);
});

test('the newest picture is meant, whoever it came from', () => {
  const sent = (...images: string[]) => ({ role: 'user' as const, text: 'x', images });
  const made = (...paths: string[]) => ({ role: 'assistant' as const, text: '', calls: [{ id: '1', name: 'make_picture', args: '', result: { text: '', made: paths } }] });
  assert.deepEqual(pictureOf([made('a.png'), sent('data:me')], 'newest'), { urls: ['data:me'] });
  assert.deepEqual(pictureOf([sent('data:me'), made('a.png', 'b.png'), { role: 'user', text: 'more' }], 'newest'), { path: 'b.png' });
  assert.deepEqual(pictureOf([made('a.png'), sent('data:1', 'data:2'), made('b.png'), made('film.mp4')], 'newest'), { path: 'b.png' });
  assert.deepEqual(pictureOf([made('a.png'), sent('data:1', 'data:2'), made('b.png')], 'original'), { urls: ['data:1', 'data:2'] });
  assert.deepEqual(pictureOf([made('a.png'), made('b.png')], 'original'), { path: 'a.png' });
  assert.deepEqual(pictureOf([{ role: 'user', text: 'x', unseen: ['data:u'] }], 'newest'), { urls: ['data:u'] });
  assert.equal(pictureOf([{ role: 'user', text: 'x' }], 'newest'), null);
});

test('the model chosen under Pictures is used, whatever name the chat repeats', async () => {
  const ready = async () => [{ id: 'comfyui/new', local: true }, { id: 'comfyui/old', local: true }];
  const used = async (model: string, meant: boolean) => {
    const { w, done } = world({ ready, meant: () => meant });
    await usePictures('change_picture', { change: 'x', model }, w);
    return (done[0] as [{ model: string }])[0].model;
  };
  for (const name of ['', 'comfyui/old', 'old', 'gone']) assert.equal(await used(name, false), 'comfyui/new');
  assert.equal(await used('comfyui/old', true), 'comfyui/old');
  assert.equal(await used('OLD', true), 'comfyui/old');
  const { w } = world({ ready });
  assert.match((await usePictures('make_picture', { prompt: 'x', model: 'gone' }, w)).text, /not ready/);
});

test('another model is meant when the user names it, or the models were looked at for this message', () => {
  const user = (text: string) => ({ role: 'user' as const, text });
  const looked = { role: 'assistant' as const, text: '', calls: [{ id: '1', name: 'picture_models', args: '' }] };
  const id = 'comfyui/flux3-image-klein-bf16';
  assert.equal(isMeant([user('Use Flux3 for this one')], id), true);
  assert.equal(isMeant([user('try klein')], id), true);
  assert.equal(isMeant([user('make the image brighter')], id), false);
  assert.equal(isMeant([user('use flux3'), user('make the jacket green')], id), false);
  assert.equal(isMeant([user('in the style of a comic'), looked], id), true);
  assert.equal(isMeant([looked, user('make the jacket green')], id), false);
});

test('a new picture never fails because it names one to change', async () => {
  const { w, done } = world({ picture: async () => [] });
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
  await usePictures('make_video', { prompt: 'she waves', start: 'last', quick: true }, here.w);
  assert.deepEqual(here.done[1], { model: 'comfyui/wan', prompt: 'she waves', quick: true, image: 'data:last' }, 'its shape is that of the picture');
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

test('a model that only changes pictures gets the one the user works on, also when a new one was asked for', async () => {
  const { w, done } = world({ makesNew: async () => false });
  await usePictures('make_picture', { prompt: 'a fox in the snow' }, w);
  assert.deepEqual(done.at(-1), [{ model: 'comfyui/here-file', prompt: 'a fox in the snow', images: [{ image_url: 'data:last' }] }, true]);
  // Without one it is asked for as it is, and ComfyUI's side says what is missing.
  const none = world({ makesNew: async () => false, picture: async () => [] });
  await usePictures('make_picture', { prompt: 'a fox' }, none.w);
  assert.equal((none.done.at(-1) as unknown[])[1], false);
});
