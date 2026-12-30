// What the user has set for the pictures and videos they make: kept in the window, and put into each request.
import type { Lora, Takes } from './types.ts';

/** How one LoRA differs from what is set for it under Providers. `off`: words of it that are not said. */
export interface Pick { on?: boolean; strength?: number; off?: string[] }
export interface Custom { width?: number; height?: number; seconds?: number; fps?: number }
/** What is '' or missing is left to the model. */
export interface Wishes {
  /** Chosen here in place of the model in use, and which one was in use then: another choice there wins again. */
  model?: { id: string; over: string };
  /** One of SHAPES for pictures or of FILMS for videos, or 'custom'. */
  preset: string; scale: string; n: number; seed: number | null; negative: string;
  /** Only looked at while the preset is 'custom'. Steps and CFG by model, as each has its own usual ones. */
  custom: Custom; steps: Record<string, number>; cfg: Record<string, number>;
  /** By kind of model, then by LoRA. */
  loras: Record<string, Record<string, Pick>>;
}
export const NOTHING: Wishes = { preset: '', scale: '', n: 1, seed: null, negative: '', custom: {}, steps: {}, cfg: {}, loras: {} };

export const SHAPES: [string, string, string][] = [['square', 'Square', '1:1'], ['portrait', 'Portrait', '3:4'], ['tall', 'Tall', '2:3'], ['very_tall', 'Phone', '9:16'], ['wide', 'Photo', '3:2'], ['very_wide', 'Wide', '16:9']];
export const FILMS: [string, string, string][] = [
  ['', 'Auto', 'Three seconds, in the shape of the picture it starts from'], ['clip', 'Quick clip', 'The fastest: a small one of two seconds, for a wave or a smile from a picture'],
  ['test', 'Quick test', 'Small and two seconds, to see whether the idea works'], ['phone', 'Phone', 'Standing, 9:16'], ['wide', 'Wide', 'Lying, 16:9'],
  ['best', 'Best quality', 'The largest this model is made for. Slow'],
];
export const QUALITY: [string, string][] = [['small', 'Draft'], ['normal', 'Normal'], ['large', 'High']];

export const fitting = (loras: Lora[], takes: Takes | null): Lora[] => (takes?.loras ? loras.filter((l) => !l.helper && l.for === takes.loras) : []);

/** A LoRA the chat model chose; `words`: those of its trigger words that it wrote. */
export interface Picked { id: string; words?: string[] }
export interface Active { on: boolean; strength: number; off: string[] }
export function stateOf(lora: Lora, wishes: Wishes): Active {
  const own = wishes.loras[lora.for]?.[lora.id];
  return { on: own?.on ?? lora.on, strength: own?.strength ?? lora.strength, off: own?.off ?? [] };
}

const sides = (size: string): [number, number] => { const [width = 0, height = 0] = size.split('x').map(Number); return [width || 0, height || 0]; };
const points = (size: string) => sides(size).reduce((a, b) => a * b, 1);

/** Which of our shapes a size has. */
export function shapeOf(size: string): string {
  const [width, height] = sides(size);
  if (!width || !height) return '';
  const ratio = width / height;
  return ratio > 1.6 ? 'very_wide' : ratio > 1.2 ? 'wide' : ratio < 0.625 ? 'very_tall' : ratio < 0.72 ? 'tall' : ratio < 0.83 ? 'portrait' : 'square';
}

/** As the Hub does it for a quick one: this shape, about so many points, in steps of 32. */
function likeSize(like: string, many: number): string {
  const [width, height] = sides(like);
  const ratio = Math.min(2.5, Math.max(0.4, width / height));
  const side = (n: number) => Math.min(1280, Math.max(256, Math.round(n / 32) * 32));
  return `${side(Math.sqrt(many * ratio))}x${side(Math.sqrt(many / ratio))}`;
}

/** What a request asks for, by the preset. */
export interface Plan { size?: string; seconds?: number; fps?: number; steps?: number; cfg?: number; quick?: true }

/** `like`: the size whose shape is wanted when the user chose none, such as that of the first picture. */
export function planOf(takes: Takes, wishes: Pick_, like = ''): Plan {
  const film = takes.service === 'video';
  const sizes = (scale: string) => takes.sizes[scale] ?? takes.sizes.normal ?? Object.values(takes.sizes)[0];
  const size = (scale: string, shape: string) => { const all = sizes(scale); return all && (all[shape] ?? all[shape.replace('very_', '')] ?? all[{ portrait: 'tall', phone: 'tall' }[shape] ?? ''] ?? all.square); };
  const { custom, preset } = wishes;
  if (preset === 'custom') {
    const usual = sides(size('normal', shapeOf(like) || (film ? 'wide' : 'square')) ?? '');
    const whole = usual[0] > 0 && `${custom.width ?? usual[0]}x${custom.height ?? usual[1]}`;
    return {
      ...(whole && { size: whole }), ...(takes.seconds && { seconds: Math.min(custom.seconds ?? takes.seconds.usual, takes.seconds.max) }),
      ...(takes.fps && custom.fps && { fps: custom.fps }), ...(takes.steps && wishes.steps[takes.model] && { steps: wishes.steps[takes.model] }), ...(takes.cfg && wishes.cfg[takes.model] && { cfg: wishes.cfg[takes.model] }),
    };
  }
  if (!film) {
    const shape = SHAPES.some(([id]) => id === preset) ? preset : shapeOf(like) || 'square';
    // A model that needs only a few steps is not hurried any more.
    const by = { small: 0.6, large: 1.3 }[wishes.scale];
    const steps = by && takes.steps && takes.steps.usual > 10 ? Math.round(takes.steps.usual * by) : undefined;
    const chosen = size(wishes.scale, shape);
    return { ...(chosen && { size: chosen }), ...(steps && { steps }) };
  }
  const long = (seconds: number) => (takes.seconds ? { seconds: Math.min(seconds, takes.seconds.max) } : {});
  const shape = shapeOf(like) || 'wide';
  const plan = (scale: string, as: string, seconds: number): Plan => { const chosen = size(scale, as); return { ...(chosen && { size: chosen }), ...long(seconds) }; };
  if (!Object.keys(takes.sizes).length && !takes.seconds) return {};
  if (preset === 'clip') return { quick: true, seconds: 2, size: likeSize(like || '640x384', 640 * 384) };
  if (preset === 'test') return plan('small', shape, 2);
  if (preset === 'phone') return plan('normal', 'phone', 5);
  if (preset === 'wide') return plan('normal', 'wide', 5);
  if (preset === 'best') {
    const most = takes.best ? points(takes.best.size) * 1.05 : 0;
    const scale = Object.entries(takes.sizes).filter(([, all]) => points(all.wide ?? '') <= most).sort(([, a], [, b]) => points(b.wide ?? '') - points(a.wide ?? ''))[0]?.[0] ?? 'normal';
    return plan(scale, shape, takes.best?.seconds ?? 5);
  }
  return plan('normal', shape, takes.seconds?.usual ?? 3);
}
type Pick_ = { preset: string; scale: string; custom: Custom; steps: Record<string, number>; cfg: Record<string, number> };

/** So many seconds it really makes: more pictures a second leave fewer of them. */
const lasts = (takes: Takes, plan: Plan) => {
  const fps = plan.fps ?? takes.fps?.usual;
  return plan.seconds && takes.most_frames && fps ? Math.min(plan.seconds, Math.round((takes.most_frames / fps) * 10) / 10) : plan.seconds;
};

/** "832 × 480 · 5 s · 16 fps" */
export function planText(takes: Takes, plan: Plan, short = false): string {
  const fps = plan.fps ?? takes.fps?.usual;
  const steps = plan.steps ?? takes.steps?.usual;
  const seconds = lasts(takes, plan);
  return [plan.size?.replace('x', ' × '), seconds && `${seconds} s`, !short && takes.service === 'video' && fps && `${fps} fps`, !short && steps && `${steps} steps`].filter(Boolean).join(' · ');
}

/** What is more than the model was made for, in words; '' when it is fine. */
export function tooMuch(takes: Takes, plan: Plan): string {
  const { best } = takes;
  if (!best || (points(plan.size ?? '1x1') <= points(best.size) * 1.05 && (plan.seconds ?? 0) <= best.seconds)) return '';
  return `This model is made for ${best.size.replace('x', ' × ')} and ${best.seconds} s. More takes many times longer and often looks worse.`;
}

/** What goes into the request beside the prompt. `given`: it works on a picture; `body`: what is asked for already. */
export function wanted(takes: Takes, wishes: Wishes, loras: Lora[], given: boolean, body: { size?: unknown; seconds?: unknown; quick?: unknown; negative_prompt?: unknown; loras?: Picked[] } = {}): Record<string, unknown> {
  const film = takes.service === 'video';
  const like = typeof body.size === 'string' ? body.size : '';
  const { size, seconds, ...plan } = planOf(takes, wishes, like);
  // The Hub knows the shape of a picture it is given, and a changed picture keeps its own size.
  const itself = given && (!film || (!like && ['', 'clip', 'test', 'best'].includes(wishes.preset))) || plan.quick || (body.quick === true && !wishes.preset);
  const negative = [wishes.negative.trim(), typeof body.negative_prompt === 'string' ? body.negative_prompt.trim() : ''].filter(Boolean).join(', ');
  const there = fitting(loras, takes);
  // One for new pictures only never changes a picture somebody gave.
  // The chat model adds to what is on; it does not bring back what was turned off here.
  const pick = (l: Lora) => (wishes.loras[l.for]?.[l.id]?.on === false ? undefined : body.loras?.find((p) => p.id === l.id));
  const used = there.map((l) => { const is = stateOf(l, wishes); const by = pick(l); return { l, is, words: by?.words?.filter((w) => !is.off.includes(w)) ?? (is.off.length ? l.triggers.filter((w) => !is.off.includes(w)) : undefined), on: is.on || !!by }; }).filter(({ l, on }) => on && !(given && l.new_only));
  const own = there.some((l) => wishes.loras[l.for]?.[l.id] || pick(l));
  return {
    ...(size && !itself && { size }),
    // What the chat model asks for stays where nothing was chosen.
    ...(seconds && !plan.quick && !(wishes.preset === '' && (body.seconds !== undefined || body.quick === true)) && { seconds }),
    ...plan,
    ...(takes.n > 1 && wishes.n > 1 && { n: Math.min(wishes.n, takes.n) }),
    ...(takes.seed && wishes.seed !== null && { seed: wishes.seed }),
    ...(takes.negative_prompt && negative && { negative_prompt: negative }),
    // Nothing is said when nothing was changed: the Hub uses those that are on.
    ...(own && { loras: used.map(({ l, is, words }) => ({ id: l.id, strength: is.strength, ...(words && { words }) })) }),
  };
}

/** The same wishes with one LoRA set another way. */
export const withPick = (wishes: Wishes, lora: Lora, change: Pick): Wishes =>
  ({ ...wishes, loras: { ...wishes.loras, [lora.for]: { ...wishes.loras[lora.for], [lora.id]: { ...wishes.loras[lora.for]?.[lora.id], ...change } } } });

/** What was kept may come from an older version, or be broken. */
export function readWishes(text: string | null): Wishes {
  try {
    const { shape, ...was } = JSON.parse(text ?? '{}') as Partial<Wishes> & { shape?: unknown };
    const old = was.preset === undefined && SHAPES.some(([id]) => id === shape) ? { preset: shape as string } : {};
    return { ...NOTHING, ...old, ...Object.fromEntries(Object.entries(was).filter(([key, value]) => key === 'model' || (key in NOTHING && (key === 'seed' ? typeof value === 'number' : typeof value === typeof NOTHING[key as keyof Wishes])))) };
  } catch { return NOTHING; }
}
