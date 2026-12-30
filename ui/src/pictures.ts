// The Hub's own tools for a chat: what can make pictures and videos here, getting more of it, and making them.
import type { Item, Result, Tool } from './agent.ts';
import { gigabytes } from './live.ts';
import type { AtAddress, ComfyView, Lora } from './types.ts';
import type { Picked } from './wishes.ts';

const tool = (name: string, description: string, properties: Record<string, unknown> = {}, required: string[] = []): Tool =>
  ({ type: 'function', function: { name, description, parameters: { type: 'object', properties, required } } });

export const SHAPES: Record<string, string> = { square: '1024x1024', wide: '1216x832', tall: '832x1216', very_wide: '1344x768', very_tall: '768x1344' };

const FILM_SHAPES: Record<string, string> = { wide: '1280x704', tall: '704x1280', square: '960x960' };
/** For the big models, which would take too long otherwise. */
const SMALL_SHAPES: Record<string, string> = { wide: '832x480', tall: '480x832', square: '640x640' };

export const PICTURE_TOOLS: Tool[] = [
  tool('picture_models', 'Lists the models that can make or change pictures, and those that make videos: those that are ready, and those that can be downloaded, with what each is good at, its size and whether it fits this computer. Use it before downloading, and when the user wants a certain style.'),
  tool('download_picture_model', 'Downloads all the files of one model to this computer. The program itself asks the user for permission and shows the size, so do not ask in words first. Ends when the model is ready.',
    { id: { type: 'string', description: 'The id from the list of downloads in picture_models' } }, ['id']),
  tool('download_from_address', 'Downloads one Stable Diffusion 1.5 or XL checkpoint (.safetensors) by its address on huggingface.co. Only for a model that is not in picture_models, when the user names one or gives an address. Never invent an address. The program itself asks the user.',
    { address: { type: 'string', description: 'https://huggingface.co/owner/model/blob/main/file.safetensors' } }, ['address']),
  tool('make_picture', 'Makes a new picture. The user sees it at once. Describe it in detail, in English. To change a picture that is there already, use change_picture.', {
    prompt: { type: 'string', description: 'What is in the picture' },
    model: { type: 'string', description: 'Leave it out: the model the user has chosen in the program is used. Only when the user names another one in the chat: its id from picture_models' },
    shape: { type: 'string', enum: Object.keys(SHAPES) },
    negative_prompt: { type: 'string', description: 'What must not be in it' },
  }, ['prompt']),
  tool('change_picture', 'Changes the newest picture of the chat: the one the user has just sent, or the one made last. The program takes the picture by itself, so call this at once when the user says what to change. Everything that is not named stays as it is. The user sees the new picture at once.', {
    change: { type: 'string', description: 'Only what the user asked to change, as a short instruction in English, such as "Replace the red car with a blue bicycle". Do not describe the rest of the picture, and add nothing the user did not ask for.' },
    picture: { type: 'string', enum: ['newest', 'original'], description: 'Leave it out. Only when the user wants to begin again from the picture before all changes: original' },
    model: { type: 'string', description: 'Leave it out: the model the user has chosen in the program is used. Only when the user names another one in the chat: its id from picture_models' },
  }, ['change']),
  tool('make_video', 'Makes a short video, from words alone or starting from a picture. It takes minutes. The user sees it when it is ready. Describe what happens and how the camera moves, in English.', {
    prompt: { type: 'string', description: 'What happens in the video' },
    model: { type: 'string', description: 'A ready model that makes videos, from picture_models. Leave it out for the usual one.' },
    shape: { type: 'string', enum: Object.keys(FILM_SHAPES) },
    seconds: { type: 'number', description: 'Leave it out, unless the user said how long: from 1 to 10. Longer takes much longer.' },
    quick: { type: 'boolean', description: 'true for a small clip of two seconds that is made fast: a wave, a smile, a sent kiss, or when the user wants it quickly' },
    start: { type: 'string', enum: ['none', 'newest'], description: 'The first picture of the video: none, or the newest one of the chat, sent by the user or made here' },
  }, ['prompt']),
];

export const PICTURE_ADVICE = 'You can make and change pictures, and make short videos, with your tools, on the computer of the user. When the user wants a picture, call make_picture at once: the model they have chosen is used by itself, so do not look at picture_models first. Translate what they want into English with care. Only the name of a person, a character or a place stays a name: write it in Latin letters, do not guess another word. Only when the user wants another model, or none is ready, look at picture_models and get the best one that fits this computer with download_picture_model. Do exactly what the user asks of a picture, no more and no less. When the user says what to change, call change_picture at once: do not describe the picture and do not ask first. Ask only when they did not say what they want. When the user asks you to correct, improve or rewrite a sentence or a prompt for a picture or a video, write the whole prompt anew, complete and in English, whatever language they write in: never only the corrected sentence. When the user says a change did not work, ask for that same change again in plainer words. Never say that a picture is ready or changed unless the tool said so, nor a video unless make_video said so.';

/** The same tools for a model that chooses by itself what to make it with. */
export const choosing = (tools: Tool[]): Tool[] => tools.map((t) => {
  if (!['make_picture', 'change_picture', 'make_video'].includes(t.function.name)) return t;
  const { properties = {}, ...parameters } = t.function.parameters as { properties?: Record<string, unknown> };
  return { ...t, function: { ...t.function, parameters: { ...parameters, properties: { ...properties,
    model: { type: 'string', description: 'The model from the list of what is here that fits best. Leave it out for the usual one.' },
    loras: { type: 'array', items: { type: 'string' }, description: `Names of LoRAs from the list, at most three, only when they clearly fit${t.function.name === 'change_picture' ? ' the change, such as another style. They work on a picture that is there too' : ''}. Write their trigger words into the text${t.function.name === 'change_picture' ? ', also when the user did not say them' : ''}.` } } } } };
});

export interface Here { id: string; film: boolean; for?: string; good_for: string }
/** What is here for pictures and videos, as the chat model reads it. Those for adults are in `loras` only when the user has turned them on, and each use is asked. */
export function whatIsHere(models: Here[], loras: Lora[]): string {
  if (!models.length) return '';
  const line = (l: Lora) => `  - LoRA ${l.id}${l.on ? ' (always on)' : ''}${l.adult ? ' (adults only, for new pictures and videos from words, only when the user clearly wants that; they are asked first)' : ''}${l.about ? `: ${l.about.slice(0, 160)}` : ''}${l.triggers.length ? ` [trigger words: ${l.triggers.slice(0, 8).map((w) => w.slice(0, 80)).join(', ')}]` : ''}`;
  const told = new Set<string>();
  const list = [false, true].flatMap((film) => models.filter((m) => m.film === film).slice(0, 12).flatMap((m, i) => {
    const mine = m.for && !told.has(m.for) ? loras.filter((l) => l.for === m.for && !l.helper).slice(0, 24) : [];
    const same = m.for && told.has(m.for) && loras.some((l) => l.for === m.for && !l.helper);
    if (m.for) told.add(m.for);
    return [`- ${m.id} (${film ? 'videos' : 'pictures'}${i ? '' : ', the usual one'})${m.good_for ? `: ${m.good_for}` : ''}${same ? '. Takes the same LoRAs as the one of its kind above' : ''}`, ...mine.map(line)];
  }));
  return ` The user lets you choose what to make it with. Here is all that is ready:\n${list.join('\n')}\nTake the usual model unless another one clearly fits better. A LoRA teaches a model a style, a character or a thing, and works only with the model it stands under. Use one only when it clearly fits what the user asks for, for a new picture, a change to one or a video, without waiting to be told: give its name in loras, and write those of its trigger words that fit into the prompt, exactly as they stand. Say in a few words what you used.\n`;
}

/** What the chat model asked for, by the names that are there. The trigger words it wrote are enough; without any the Hub says all. */
export function pickedFrom(asked: unknown, prompt: string, loras: Lora[]): Picked[] {
  const names = (Array.isArray(asked) ? asked : typeof asked === 'string' ? asked.split(',') : []).map((n) => String((n as { id?: unknown; name?: unknown } | null)?.id ?? (n as { name?: unknown } | null)?.name ?? n).trim().replace(/^LoRA /i, '').toLowerCase());
  return loras.filter((l) => !l.helper && names.includes(l.id.toLowerCase())).slice(0, 3).map((l) => {
    const words = l.triggers.filter((w) => prompt.toLowerCase().includes(w.toLowerCase()));
    return { id: l.id, ...(words.length && { words }) };
  });
}

export type Which = 'newest' | 'original';

/** The newest picture of a chat, whoever it came from, or the one all changes began with: sent by the user, or a file made here. */
export function pictureOf(items: Item[], which: Which): { urls: string[] } | { path: string } | null {
  const all = items.flatMap((i): ({ urls: string[] } | { path: string })[] => {
    if (i.role === 'user') { const urls = i.images ?? i.unseen; return urls?.length ? [{ urls }] : []; }
    return (i.calls ?? []).flatMap((c) => c.result?.made ?? []).filter((path) => !/\.(mp4|webm)$/.test(path)).map((path) => ({ path }));
  });
  return (which === 'newest' ? all.at(-1) : all.findLast((p) => 'urls' in p) ?? all[0]) ?? null;
}

/** Words in the names of models that say nothing of which one. */
const COMMON = new Set(['image', 'picture', 'video', 'edit', 'turbo', 'base', 'fast', 'preview', 'comfyui', 'model', 'high', 'noise']);

/** Does the newest message of the user name this model, or were the models looked at to answer it? */
export function isMeant(items: Item[], model: string): boolean {
  const at = items.findLastIndex((i) => i.role === 'user');
  if (items.slice(at + 1).some((i) => i.role === 'assistant' && i.calls?.some((c) => ['picture_models', 'download_picture_model', 'download_from_address'].includes(c.name)))) return true;
  const words = (text: string) => text.toLowerCase().split(/[^\p{L}\p{N}]+/u);
  const asked = new Set(words(items[at]?.text ?? ''));
  return words(model.slice(model.lastIndexOf('/') + 1)).some((w) => w.length > 3 && /\p{L}/u.test(w) && !COMMON.has(w) && asked.has(w));
}

export interface Ready { id: string; local: boolean }
export interface World {
  view: () => Promise<ComfyView>;
  /** The models for pictures that are on, the one in use first. */
  ready: () => Promise<Ready[]>;
  /** The same for videos. */
  readyFilms: () => Promise<Ready[]>;
  /** The user says yes or no. */
  allow: (title: string, text: string) => Promise<boolean>;
  /** Gives the id of the new model, as programs write it. */
  get: (id: string) => Promise<string>;
  look: (address: string) => Promise<AtAddress>;
  getAddress: (address: string) => Promise<string>;
  /** false for one that only changes pictures. */
  makesNew: (model: string) => Promise<boolean>;
  make: (body: Record<string, unknown>, change: boolean) => Promise<string[]>;
  film: (body: Record<string, unknown>) => Promise<string[]>;
  /** The pictures that are meant, as data: addresses. */
  picture: (which: Which) => Promise<string[]>;
  /** The user means this model by what they wrote now, or lets the chat model choose; if not, the one chosen in the program is used. */
  meant: (model: string, film: boolean) => boolean;
  /** The user has said which picture the next one is made from. */
  aimed?: boolean;
  /** false for one that cannot work on a picture. */
  takesPicture?: (model: string) => Promise<boolean>;
  /** The LoRAs the chat model may choose from, and the kind of each model. */
  loras?: Lora[];
  kindOf?: (model: string) => string | undefined;
  /** What was made, for a model that can look at it; empty for another. */
  see: (paths: string[]) => Promise<string[]>;
}

const NO_COMFY: Result = { failed: true, text: 'Ask the user to choose their ComfyUI first: in Omni AI Hub under Providers, ComfyUI.' };
const NO: Result = { failed: true, text: 'The user said no. Do not try again unless they ask for it.' };

export async function usePictures(name: string, input: Record<string, unknown>, world: World): Promise<Result> {
  const text = (key: string) => (typeof input[key] === 'string' ? (input[key] as string).trim() : '');
  if (name === 'picture_models') {
    const [view, ready, films] = await Promise.all([world.view(), world.ready(), world.readyFilms()]);
    const tell = (m: Ready) => { const set = view.sets.find((s) => m.id.endsWith(`/${s.model}`)); return { model: m.id, runs: m.local ? 'on this computer' : 'online, may cost money', ...(set && { good_for: set.good_for }) }; };
    return { text: JSON.stringify({
      ...(!view.folder && { note: `Nothing can be downloaded yet. ${NO_COMFY.text}` }),
      ready: ready.map(tell), ready_for_videos: films.map(tell),
      downloads: view.sets.filter((s) => s.missing > 0).map((s) => ({ id: s.id, name: s.name, good_for: s.good_for, makes: s.video ? 'videos' : 'pictures', changes_pictures: s.changes, download: gigabytes(s.missing), on_this_computer: { fits: 'fits', slower: 'works, but slower' }[s.fit as string] ?? 'too big', licence: s.license })),
    }) };
  }
  if (name === 'download_picture_model') {
    const view = await world.view();
    const set = view.sets.find((s) => s.id === text('id'));
    if (!set) return { failed: true, text: `There is no download "${text('id')}". Look at picture_models.` };
    if (set.fit === 'too_big') return { failed: true, text: `${set.name} is too big for this computer. Choose another one.` };
    if (!view.folder) return NO_COMFY;
    if (set.missing > 0 && !(await world.allow(`Download ${set.name}?`, `${gigabytes(set.missing)} from Hugging Face, into the models folder of ${view.folder}. ${set.good_for} Licence: ${set.license}.${set.fit === 'slower' ? ' It works on this computer, but slowly.' : ''}`))) return NO;
    return { text: `It is ready. Use it in ${set.video ? 'make_video' : 'make_picture'} as model "${await world.get(set.id)}".` };
  }
  if (name === 'download_from_address') {
    const view = await world.view();
    if (!view.folder) return NO_COMFY;
    const found = await world.look(text('address'));
    if (found.fit === 'too_big') return { failed: true, text: `${found.name} is too big for this computer.` };
    const about = `${gigabytes(found.size)}, from ${found.repo} on Hugging Face, into the models folder of ${view.folder}. ${found.kind}. Licence: ${found.license}.\n\nOmni AI Hub has not checked this model: anybody can put one there. Say yes only if you know it.`;
    if (!(await world.allow(`Download ${found.name}?`, about))) return NO;
    return { text: `It is ready. Use it in make_picture as model "${await world.getAddress(text('address'))}".` };
  }
  const film = name === 'make_video';
  const changes = name === 'change_picture';
  const wish = text(changes ? 'change' : 'prompt');
  const ready = await (film ? world.readyFilms() : world.ready());
  const usual = ready[0]?.id;
  // A model writes names it saw before, often without the part of the provider.
  const said = text('model').toLowerCase();
  const named = ready.find((m) => m.id.toLowerCase() === said) ?? ready.find((m) => m.id.toLowerCase().endsWith(`/${said}`));
  const picks = pickedFrom(input.loras, wish, world.loras ?? []);
  const kind = world.loras?.find((l) => l.id === picks[0]?.id)?.for;
  // A LoRA was named and no model: then the first one it works with.
  // For a picture that is there it must be one that can work on it.
  const onPicture = changes || (film && !!text('start') && text('start') !== 'none');
  let byLora: string | undefined;
  if (!said && kind && world.kindOf && usual && world.kindOf(usual) !== kind) {
    for (const m of ready) if (!byLora && world.kindOf(m.id) === kind && world.meant(m.id, film) && (!onPicture || (await world.takesPicture?.(m.id)) !== false)) byLora = m.id;
  }
  const model = said && world.meant(named?.id ?? said, film) ? named?.id ?? text('model') : byLora ?? usual;
  if (!model) return { failed: true, text: `No model for ${film ? 'videos' : 'pictures'} is ready. Look at picture_models and get one.` };
  const known = ready.find((m) => m.id === model);
  if (!known) return { failed: true, text: `"${model}" is not ready. Ready are: ${ready.map((m) => m.id).join(', ') || 'none'}.` };
  if (!wish) return { failed: true, text: changes ? 'Say what to change.' : 'The prompt is empty.' };
  const wants = changes || (film && (text('start') ? text('start') !== 'none' : !!world.aimed && !!ready.find((m) => m.id === model)?.local && (await world.takesPicture?.(model)) !== false));
  const sources = wants ? await world.picture(text('picture') === 'original' ? 'original' : 'newest') : [];
  if (wants && !sources.length) return { failed: true, text: 'There is no picture in this chat yet. Make one with make_picture.' };
  if (!known.local && !(await world.allow(film ? 'Make a video online?' : 'Make a picture online?', `With ${model}. It may cost ${film ? 'a few dollars' : 'money'}. “${wish.slice(0, 300)}”`))) return NO;
  // Models often ask for a new picture where the user works on one that is there. One that only changes pictures gets it.
  // So does one the user has chosen a picture for: they expect to see it changed.
  const base = !film && !changes && known.local && (!(await world.makesNew(model)) || (world.aimed && (await world.takesPicture?.(model)))) ? await world.picture('newest') : [];
  let used = picks.filter((p) => !world.kindOf || world.loras?.find((l) => l.id === p.id)?.for === world.kindOf(model));
  // One for adults never goes on a picture that is there, turned on or not.
  const adult = (p: Picked) => !!world.loras?.find((l) => l.id === p.id)?.adult;
  if (sources.length || base.length) used = used.filter((p) => !adult(p));
  // One that the user has not turned on is asked for each time.
  const daring = used.filter((p) => { const l = world.loras?.find((x) => x.id === p.id); return l?.adult && !l.on; });
  if (daring.length && (!known.local || !(await world.allow(daring.length === 1 ? 'Use a LoRA for adults?' : 'Use LoRAs for adults?', `${daring.map((p) => p.id).join(', ')}. The chat wants it for: “${wish.slice(0, 300)}”. If you say no, it is made without it.`)))) used = used.filter((p) => !daring.includes(p));
  const loras = used.length > 0 && known.local && { loras: used };
  const left = picks.filter((p) => !used.includes(p)).map((p) => p.id);
  const by = `${left.length ? ` Without ${left.join(', ')}: ${sources.length || base.length ? 'a LoRA works only with its own kind of model, and one for adults never on a picture that is there' : 'it is for another kind of model, or the user said no'}.` : ''} Made with ${model.slice(model.indexOf('/') + 1)}${loras ? ` and ${used.map((p) => p.id).join(', ')}` : ''}.`;
  if (film) {
    if (sources.length && !known.local) return { failed: true, text: 'Online models make videos only from words here. Use one on this computer, or leave out start.' };
    const seconds = Number(input.seconds) ? { seconds: Math.min(10, Math.max(1, Number(input.seconds))) } : {};
    const quick = input.quick === true;
    const shapes = /14b/i.test(model) ? SMALL_SHAPES : FILM_SHAPES;
    const made = await world.film({ model, prompt: wish, ...loras, ...(known.local && { ...(quick ? { quick } : { ...((text('shape') || !sources.length) && { size: shapes[text('shape')] ?? shapes.wide }), ...seconds }), ...(sources.length && { image: sources.at(-1) }) }) });
    return { made, text: `Done. The user sees the video now.${by}` };
  }
  const made = await world.make(base.length
    ? { model, prompt: wish, ...loras, images: base.map((image_url) => ({ image_url })) } : changes
    ? { model, prompt: `${/[.!?]$/.test(wish) ? wish : `${wish}.`} Keep everything else exactly as it is in the picture.`, ...loras, images: sources.map((image_url) => ({ image_url })) }
    : { model, prompt: wish, ...loras, size: SHAPES[text('shape')] ?? SHAPES.square, ...(text('negative_prompt') && known.local && { negative_prompt: text('negative_prompt') }) }, changes || base.length > 0);
  const look = await world.see(made);
  const done = `Done. The user sees the picture now.${by}`;
  if (!look.length) return { made, text: `${done} You cannot see it, so do not describe how it looks.` };
  return { made, shown: look.length, look, text: `${done} It comes next: look at it, and tell the user in a sentence or two what is really there. If something they asked for is missing, say so and offer to try again.` };
}
