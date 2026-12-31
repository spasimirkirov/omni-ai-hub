// What was downloaded (src-tauri/src/downloads.rs): how far one is, how quick it goes and when it was.
import type { Download } from './types.ts';

export const partOf = (d: Pick<Download, 'done' | 'size'>): number | null => (d.size ? Math.min(100, Math.floor((100 * d.done) / d.size)) : null);

/** How far all that goes on is together; '' when nothing does. For the menu. */
export function goingOn(list: Download[]): string {
  const now = list.filter((d) => d.state === 'now');
  if (!now.length) return '';
  const known = now.filter((d) => d.size && !d.note);
  const part = partOf({ done: known.reduce((n, d) => n + d.done, 0), size: known.reduce((n, d) => n + d.size, 0) });
  return part === null ? '…' : `${part}%`;
}

export interface Seen { at: number; done: number }
/** Bytes a second over the last looks at it, null until it is known. */
export function speed(seen: Seen[]): number | null {
  const [first, last] = [seen[0], seen.at(-1)];
  if (!first || !last || last.at - first.at < 1500 || last.done <= first.done) return null;
  return ((last.done - first.done) * 1000) / (last.at - first.at);
}

export function left(ms: number): string {
  const minutes = Math.round(ms / 60_000);
  if (minutes < 1) return 'less than a minute left';
  return minutes < 60 ? `${minutes} min left` : `${Math.floor(minutes / 60)} h ${minutes % 60} min left`;
}

const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();
export function day(at: number, now = Date.now()): string {
  const [when, today] = [new Date(at), new Date(now)];
  if (sameDay(when, today)) return 'Today';
  if (sameDay(when, new Date(today.getFullYear(), today.getMonth(), today.getDate() - 1))) return 'Yesterday';
  return when.toLocaleDateString('en-US', { month: 'long', day: 'numeric', ...(when.getFullYear() !== today.getFullYear() && { year: 'numeric' }) });
}

/** By the day they began, in the order they came. */
export function byDay(list: Download[], now = Date.now()): [string, Download[]][] {
  const days: [string, Download[]][] = [];
  for (const d of list) {
    const name = day(d.at, now);
    const last = days.at(-1);
    if (last?.[0] === name) last[1].push(d); else days.push([name, [d]]);
  }
  return days;
}
