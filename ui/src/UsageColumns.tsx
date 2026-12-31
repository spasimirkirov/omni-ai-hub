import { useState } from 'react';
import { count, money } from './logic.ts';
import type { UsagePart } from './types.ts';
import { columns, dollars, OTHERS, ticks, whoIsShown } from './usageChart.ts';
import type { Measure } from './usageChart.ts';
import { cx } from './ui.tsx';

/** Checked together against the dark panel for people who see colours differently: keep the order. */
const COLOURS = ['#338ced', '#e76624', '#00a888', '#d28e05', '#e24d8b', '#0aac23', '#9887ef', '#eb6263'];
const REST = '#6b7389';
const HEIGHT = 260;

export const shortDay = (name: string) => new Date(`${name}T12:00`).toLocaleDateString('en-US', { month: 'short', day: 'numeric' });

/** Who used how much and when. `times`: days, or the hours "00" to "23". */
export function UsageChart({ times, parts, measure, name }: { times: string[]; parts: UsagePart[]; measure: Measure; name: (id: string) => string }) {
  const [at, setAt] = useState<number | null>(null);
  const [only, setOnly] = useState<number | null>(null);
  const hours = times[0]?.length === 2;
  // Weeks instead of days when there are too many to see.
  const step = times.length > 92 ? 7 : 1;
  const who = whoIsShown(parts);
  const cols = columns(times, step, parts, who, measure);
  const side = ticks(Math.max(...cols.map((c) => c.sum), 0), measure !== 'cost_nano');
  const top = side.at(-1)!;
  const colour = (i: number) => (who[i] === OTHERS ? REST : COLOURS[i]!);
  const called = (i: number) => (who[i] === OTHERS ? 'All others' : name(who[i]!));
  const show = (n: number) => (measure === 'cost_nano' ? money(n) : count(n));
  const when = (from: string) => (hours ? `${from}:00` : shortDay(from));
  const sums = who.map((_, i) => cols.reduce((n, c) => n + c.values[i]!, 0));
  const every = Math.max(1, Math.ceil(cols.length / 10));
  const seen = at === null ? undefined : cols[at];
  return (
    <figure>
      <div className="flex gap-2 pt-2">
        <div aria-hidden className="relative w-14 shrink-0 text-right text-[12px] text-muted tabular-nums" style={{ height: HEIGHT }}>
          {side.map((n) => <span key={n} className="absolute right-1 translate-y-1/2" style={{ bottom: `${(n / top) * 100}%` }}>{measure === 'cost_nano' ? dollars(n, side[1]!) : count(n)}</span>)}
        </div>
        <div className="relative min-w-0 flex-1" onMouseLeave={() => setAt(null)}>
          <div className="relative" style={{ height: HEIGHT }} role="img" aria-label="Columns by time, split by who used it. The same numbers are under “Who used what”.">
            {side.map((n) => <div key={n} className="absolute inset-x-0 h-px bg-line" style={{ bottom: `${(n / top) * 100}%` }} />)}
            <div className="absolute inset-0 flex">
              {cols.map((c, i) => (
                <div key={c.from} className={cx('flex h-full min-w-0 flex-1 items-end justify-center px-px', at === i && 'bg-raised/60')} onMouseEnter={() => setAt(i)}>
                  <div className="flex h-full w-full max-w-6 flex-col-reverse justify-start">
                    {c.values.map((v, k) => v > 0 && <div key={k} className={cx('shrink-0 border-panel bg-clip-padding last:rounded-t', (v / top) * HEIGHT > 5 && 'border-t-2')} style={{ height: `max(1px, ${(v / top) * 100}%)`, backgroundColor: colour(k), opacity: only === null || only === k ? 1 : 0.2 }} />)}
                  </div>
                </div>
              ))}
            </div>
          </div>
          <div aria-hidden className="mt-1 flex h-5 text-[12px] text-muted tabular-nums">
            {cols.map((c, i) => <span key={c.from} className="relative min-w-0 flex-1">{(cols.length - 1 - i) % every === 0 && <span className="absolute left-1/2 -translate-x-1/2 whitespace-nowrap">{when(c.from)}</span>}</span>)}
          </div>
          {seen && (
            <div className="pointer-events-none absolute top-2 z-10 w-72 rounded-lg border border-line bg-panel px-3 py-2 text-[13px] shadow-lg"
              style={at! < cols.length / 2 ? { left: `calc(${((at! + 1) / cols.length) * 100}% + 8px)` } : { right: `calc(${((cols.length - at!) / cols.length) * 100}% + 8px)` }}>
              <p className="mb-1 flex justify-between gap-3"><b>{step > 1 && 'Week from '}{when(seen.from)}</b><b className="tabular-nums">{show(seen.sum)}</b></p>
              {seen.sum === 0 ? <p className="text-muted">Nothing</p> : [...seen.values.keys()].filter((k) => seen.values[k]! > 0).sort((a, b) => seen.values[b]! - seen.values[a]!).map((k) => (
                <p key={k} className="flex items-center gap-2"><span aria-hidden className="size-2.5 shrink-0 rounded-sm" style={{ background: colour(k) }} /><span className="min-w-0 flex-1 truncate">{called(k)}</span><span className="tabular-nums">{show(seen.values[k]!)}</span></p>
              ))}
            </div>
          )}
        </div>
      </div>
      <ul aria-label="Colours" className="mt-4 grid grid-cols-2 gap-x-8 gap-y-1 text-[13px] min-[1300px]:grid-cols-3" onMouseLeave={() => setOnly(null)}>
        {who.map((id, k) => (
          <li key={id} className="flex items-center gap-2 rounded px-1 py-0.5 hover:bg-raised" onMouseEnter={() => setOnly(k)}>
            <span aria-hidden className="size-2.5 shrink-0 rounded-sm" style={{ background: colour(k) }} />
            <span className="min-w-0 flex-1 truncate" title={called(k)}>{called(k)}</span><span className="text-muted tabular-nums">{show(sums[k]!)}</span>
          </li>
        ))}
      </ul>
    </figure>
  );
}
