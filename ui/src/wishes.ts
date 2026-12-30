// What the user has set for the pictures and videos they make: kept in the window, and put into each request.
import type { Lora, Takes } from './types.ts';

/** How one LoRA differs from what is set for it under Providers. `off`: words of it that are not said. */
export interface Pick { on?: boolean; strength?: number; off?: string[] }
/** What is '' or missing is left to the model. */
export interface Wishes {
  /** Chosen here in place of the model in use, and which one was in use then: another choice there wins again. */
  model?: { id: string; over: string };
  shape: string; scale: string; n: number; seed: number | null; negative: string; seconds?: number;
  /** By model, as each has its own usual ones. */
  steps: Record<string, number>; cfg: Record<string, number>;
  /** By kind of model, then by LoRA. */
  loras: Record<string, Record<string, Pick>>;
}
export const NOTHING: Wishes = { shape: '', scale: '', n: 1, seed: null, negative: '', steps: {}, cfg: {}, loras: {} };

export const SHAPES: [string, string][] = [['square', 'Square'], ['wide', 'Wide'], ['tall', 'Tall'], ['very_wide', 'Very wide'], ['very_tall', 'Very tall']];

export const fitting = (loras: Lora[], takes: Takes | null): Lora[] => (takes?.loras ? loras.filter((l) => !l.helper && l.for === takes.loras) : []);

export interface Active { on: boolean; strength: number; off: string[] }
export function stateOf(lora: Lora, wishes: Wishes): Active {
  const own = wishes.loras[lora.for]?.[lora.id];
  return { on: own?.on ?? lora.on, strength: own?.strength ?? lora.strength, off: own?.off ?? [] };
}

/** Which of our shapes a size has. */
export function shapeOf(size: string): string {
  const [width = 0, height = 0] = size.split('x').map(Number);
  if (!width || !height) return '';
  const ratio = width / height;
  return ratio > 1.6 ? 'very_wide' : ratio > 1.2 ? 'wide' : ratio < 0.625 ? 'very_tall' : ratio < 0.83 ? 'tall' : 'square';
}

/** The size to ask for. `like`: whose shape it has when the user chose none. */
export function sizeOf(takes: Takes, wishes: { shape: string; scale: string }, like = ''): string | undefined {
  const sizes = takes.sizes[wishes.scale] ?? takes.sizes.normal ?? Object.values(takes.sizes)[0];
  if (!sizes) return undefined;
  const shape = wishes.shape || shapeOf(like) || (takes.service === 'video' ? 'wide' : 'square');
  return sizes[shape] ?? sizes[shape.replace('very_', '')] ?? sizes.square;
}

/** What goes into the request beside the prompt. `given`: it works on a picture; `body`: what is asked for already. */
export function wanted(takes: Takes, wishes: Wishes, loras: Lora[], given: boolean, body: { size?: unknown; negative_prompt?: unknown } = {}): Record<string, unknown> {
  const { model } = takes;
  const film = takes.service === 'video';
  const size = film || !given ? sizeOf(takes, wishes, typeof body.size === 'string' ? body.size : '') : undefined;
  const negative = [wishes.negative.trim(), typeof body.negative_prompt === 'string' ? body.negative_prompt.trim() : ''].filter(Boolean).join(', ');
  const there = fitting(loras, takes);
  // One for adults never changes a picture somebody gave.
  const used = there.map((l) => ({ l, is: stateOf(l, wishes) })).filter(({ l, is }) => is.on && !(given && l.adult));
  const own = there.some((l) => wishes.loras[l.for]?.[l.id]);
  return {
    ...(size && { size }),
    ...(takes.n > 1 && wishes.n > 1 && { n: Math.min(wishes.n, takes.n) }),
    ...(takes.seed && wishes.seed !== null && { seed: wishes.seed }),
    ...(takes.steps && wishes.steps[model] && { steps: wishes.steps[model] }),
    ...(takes.cfg && wishes.cfg[model] && { cfg: wishes.cfg[model] }),
    ...(takes.negative_prompt && negative && { negative_prompt: negative }),
    ...(takes.seconds && wishes.seconds && { seconds: Math.min(wishes.seconds, takes.seconds.max) }),
    // Nothing is said when nothing was changed: the Hub uses those that are on.
    ...(own && { loras: used.map(({ l, is }) => ({ id: l.id, strength: is.strength, ...(is.off.length && { words: l.triggers.filter((w) => !is.off.includes(w)) }) })) }),
  };
}

/** The same wishes with one LoRA set another way. */
export const withPick = (wishes: Wishes, lora: Lora, change: Pick): Wishes =>
  ({ ...wishes, loras: { ...wishes.loras, [lora.for]: { ...wishes.loras[lora.for], [lora.id]: { ...wishes.loras[lora.for]?.[lora.id], ...change } } } });

/** What was kept may come from an older version, or be broken. */
export function readWishes(text: string | null): Wishes {
  try {
    const was = JSON.parse(text ?? '{}') as Partial<Wishes>;
    return { ...NOTHING, ...Object.fromEntries(Object.entries(was).filter(([key, value]) => key === 'model' || key === 'seconds' || (key in NOTHING && (key === 'seed' ? typeof value === 'number' : typeof value === typeof NOTHING[key as keyof Wishes])))) };
  } catch { return NOTHING; }
}
