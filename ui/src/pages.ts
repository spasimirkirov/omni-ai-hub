// Pages of a search whose site only says "and then this": which are known, and where the user was.

/** Cards on one page. */
export const PER_PAGE = 24;
/** A site gives many at once; each such batch, asked for by its cursor, is a few pages. */
export type Step = [cursor: string, part: number];
export interface Place { steps: Step[]; at: number }
export const START: Place = { steps: [['', 0]], at: 0 };

/** After a batch was read: how many pages it is, and what comes after it. */
export function read(place: Place, count: number, next: string): Place {
  const [cursor, part] = place.steps[place.at]!;
  const parts = Math.max(1, Math.ceil(count / PER_PAGE));
  const begin = place.steps.findIndex(([c]) => c === cursor);
  const rest = place.steps.slice(begin).filter(([c]) => c !== cursor);
  // The site may have changed since: what was known after another cursor is not true any more.
  const after: Step[] = !next ? [] : rest[0]?.[0] === next ? rest : [[next, 0]];
  return { steps: [...place.steps.slice(0, begin), ...Array.from({ length: parts }, (_, n): Step => [cursor, n]), ...after], at: begin + Math.min(part, parts - 1) };
}

/** What the row of numbers shows; 0 is a gap. */
export function numbers(at: number, total: number): number[] {
  const shown = [...new Set([1, at, at + 1, at + 2, total])].filter((n) => n >= 1 && n <= total).sort((a, b) => a - b);
  return shown.flatMap((n, i) => (i && n - shown[i - 1]! === 2 ? [n - 1, n] : i && n - shown[i - 1]! > 2 ? [0, n] : [n]));
}

const KEEP = 30;
const NAME = 'lora-pages';
type Store = Pick<Storage, 'getItem' | 'setItem'>;
const all = (store: Store): [string, Place][] => {
  try { const read_: unknown = JSON.parse(store.getItem(NAME) ?? '[]'); return Array.isArray(read_) ? (read_ as [string, Place][]).filter((e) => e?.[1]?.steps?.[e[1].at]) : []; } catch { return []; }
};
/** Where the user was in this search, also after a restart. */
export const placeOf = (key: string, store: Store = localStorage): Place => all(store).find(([k]) => k === key)?.[1] ?? START;
export function keepPlace(key: string, place: Place, store: Store = localStorage): void {
  store.setItem(NAME, JSON.stringify([[key, place], ...all(store).filter(([k]) => k !== key)].slice(0, KEEP)));
}
