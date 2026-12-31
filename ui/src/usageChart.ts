// The numbers behind the chart of Usage: columns by time, each split by who used it.
import type { UsagePart } from './types.ts';

export type Measure = 'cost_nano' | 'requests' | 'tokens';
type Numbers = Pick<UsagePart, 'requests' | 'input' | 'output' | 'cost_nano'>;
export const valueOf = (s: Numbers, m: Measure): number => (m === 'tokens' ? s.input + s.output : s[m]);

/** As many as there are colours; the smaller ones are one together. */
const SHOWN = 7;
export const OTHERS = '\0others';

/** Who gets a colour, the biggest first. The same for each measure, so that nobody changes colour with it. */
export function whoIsShown(parts: UsagePart[]): string[] {
  const all = { cost_nano: 0, requests: 0, tokens: 0 };
  const measures = Object.keys(all) as Measure[];
  for (const p of parts) for (const m of measures) all[m] += valueOf(p, m);
  const weight = new Map<string, number>();
  for (const p of parts) weight.set(p.name, (weight.get(p.name) ?? 0) + measures.reduce((n, m) => n + (all[m] ? valueOf(p, m) / all[m] : 0), 0));
  const names = [...weight].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).map(([name]) => name);
  // One small one alone needs no "others".
  return names.length <= SHOWN + 1 ? names : [...names.slice(0, SHOWN), OTHERS];
}

export interface Column { from: string; values: number[]; sum: number }
/** One column for each time, or for each `step` of them, with a value for each of `who`. */
export function columns(times: string[], step: number, parts: UsagePart[], who: string[], measure: Measure): Column[] {
  const others = who.indexOf(OTHERS);
  const place = new Map(times.map((t, i) => [t, i]));
  // The last column is always a whole one.
  const lead = (step - (times.length % step)) % step;
  const made: Column[] = Array.from({ length: Math.ceil(times.length / step) }, (_, i) => ({ from: times[Math.max(0, i * step - lead)]!, values: who.map(() => 0), sum: 0 }));
  for (const p of parts) {
    const at = place.get(p.at);
    const known = who.indexOf(p.name);
    const which = known >= 0 ? known : others;
    if (at === undefined || which < 0) continue;
    const column = made[Math.floor((at + lead) / step)]!;
    const value = valueOf(p, measure);
    column.values[which]! += value;
    column.sum += value;
  }
  return made;
}

/** Round numbers for the side of the chart, from 0 to over the highest column. */
export function ticks(most: number, whole: boolean): number[] {
  if (most <= 0) return [0, 1];
  const rough = most / 4;
  const power = 10 ** Math.floor(Math.log10(rough));
  let step = [1, 2, 2.5, 5, 10].map((n) => n * power).find((n) => n >= rough * 0.999)!;
  if (whole) step = Math.max(1, Math.ceil(step));
  return Array.from({ length: Math.ceil(most / step - 1e-9) + 1 }, (_, i) => i * step);
}

/** Dollars for the side of the chart: as short as they stay different. */
export function dollars(nano: number, step: number): string {
  const digits = Math.min(6, Math.max(0, Math.ceil(-Math.log10(step / 1e9) - 1e-9) + (/^[1-9]0*$/.test(String(Math.round(step))) ? 0 : 1)));
  return nano === 0 ? '$0' : `$${(nano / 1e9).toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits })}`;
}
