// What the Library shows, and in what order.
import { isFilm } from './files.ts';
import type { Shelf, Work } from './types.ts';

export type Only = 'pictures' | 'videos' | 'given';
export interface Shown extends Work { ratio: number; of: Shelf }

const kindOf = (w: Work): Only => (w.given ? 'given' : isFilm(w.path) ? 'videos' : 'pictures');
/** Nothing chosen: everything. */
export const fits = (w: Work, only: Only[]) => !only.length || only.includes(kindOf(w));

/** One very long picture must not take a whole row. Where the size is not known, the usual shape. */
const shape = (w: Work) => (w.width && w.height ? Math.min(2.2, Math.max(0.5, w.width / w.height)) : isFilm(w.path) ? 16 / 9 : 1);

/** Of all folders together, the newest first. */
export const wallOf = (shelves: Shelf[], only: Only[]): Shown[] =>
  shelves.flatMap((of) => of.works.filter((w) => fits(w, only)).map((w) => ({ ...w, of, ratio: shape(w) }))).sort((a, b) => b.at - a.at);

export const monthOf = (at: number) => new Date(at).toLocaleDateString('en-US', { month: 'long', year: 'numeric' });

/** In parts by a name, in the order they come. */
export function inParts<T>(list: T[], name: (one: T) => string): [string, T[]][] {
  const parts = new Map<string, T[]>();
  for (const one of list) parts.set(name(one), [...(parts.get(name(one)) ?? []), one]);
  return [...parts];
}
