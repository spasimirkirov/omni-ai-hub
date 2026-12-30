// The LoRAs the user wants for the pictures they make now, in place of those that are on under Providers.
import type { Lora, LorasView } from './types.ts';

/** By the kind of model: how strong each one is. A kind that is not here uses what is on. Kept until the Hub is closed. */
export type Picks = Record<string, Record<string, number>>;

/** The kind of model; '' when it takes no LoRAs from here. */
export const kindOf = (view: LorasView | null, model: string): string => view?.models.find(([id]) => model.endsWith(`/${id}`))?.[1] ?? '';
export const fitting = (view: LorasView | null, model: string): Lora[] => { const kind = kindOf(view, model); return kind ? view!.loras.filter((l) => !l.helper && l.for === kind) : []; };

/** Those that will be used, with how strong they are. */
export function chosenOf(view: LorasView | null, model: string, picks: Picks): Record<string, number> {
  const there = fitting(view, model);
  const own = picks[kindOf(view, model)];
  return Object.fromEntries(there.filter((l) => (own ? l.id in own : l.on)).map((l) => [l.id, own?.[l.id] ?? l.strength]));
}

/** For the request; nothing when the user chose nothing, so those that are on are used. One for adults never changes a given picture. */
export function lorasFor(view: LorasView | null, model: string, picks: Picks, change: boolean): { loras?: { id: string; strength: number }[] } {
  if (!picks[kindOf(view, model)]) return {};
  const adult = new Set(fitting(view, model).filter((l) => l.adult).map((l) => l.id));
  return { loras: Object.entries(chosenOf(view, model, picks)).filter(([id]) => !change || !adult.has(id)).map(([id, strength]) => ({ id, strength })) };
}
