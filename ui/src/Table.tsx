import { ArrowDown, ArrowUp, ChevronsUpDown } from 'lucide-react';
import type { ReactNode } from 'react';
import { useEffect, useRef, useState } from 'react';
import type { Sort } from './logic.ts';
import { sorted } from './logic.ts';
import { Button, cx, useParts } from './ui.tsx';

export interface Column<T> {
  id: string;
  title: string;
  /** What it is sorted by. Without it the column cannot be sorted. null goes last. */
  by?: (row: T) => string | number | null | undefined;
  cell: (row: T) => ReactNode;
  /** How wide it is; the columns without it share what is left. Also "@max-[700px]:hidden" for what a narrow window can do without. */
  className?: string;
  right?: boolean;
  /** A number of which the biggest is asked for first. */
  biggest?: boolean;
  /** Only read out: the column speaks for itself. */
  quiet?: boolean;
}

/** What is chosen in a list, to do one thing with all of it. `ids`: those that are shown and can be chosen; only they count. */
export function usePicked(ids: string[]) {
  const [on, setOn] = useState<ReadonlySet<string>>(new Set());
  const list = ids.filter((id) => on.has(id));
  return {
    list,
    has: (id: string) => on.has(id),
    all: ids.length > 0 && list.length === ids.length,
    can: (id: string) => ids.includes(id),
    toggle: (id: string) => setOn((was) => { const next = new Set(was); if (!next.delete(id)) next.add(id); return next; }),
    every: () => setOn(new Set(list.length === ids.length ? [] : ids)),
    clear: () => setOn(new Set()),
    none: !ids.length,
  };
}
export type Picked = ReturnType<typeof usePicked>;

export function Tick({ name, on, some, disabled, onChange, className }: { name: string; on: boolean; some?: boolean; disabled?: boolean; onChange: () => void; className?: string }) {
  const box = useRef<HTMLInputElement>(null);
  useEffect(() => { if (box.current) box.current.indeterminate = !!some && !on; }, [some, on]);
  return <input ref={box} type="checkbox" aria-label={name} title={name} checked={on} disabled={disabled} onChange={onChange} className={cx('size-4 cursor-pointer align-middle accent-accent disabled:cursor-default disabled:opacity-40', className)} />;
}
/** The box above a list, for all that is shown, on all its pages. */
export const TickAll = ({ picked, disabled }: { picked: Picked; disabled?: boolean }) =>
  <Tick name={picked.all ? 'Deselect all' : 'Select all'} on={picked.all} some={picked.list.length > 0} disabled={disabled || picked.none} onChange={picked.every} />;
/** The same with words, where there is no table. */
export const PickAll = ({ picked, disabled }: { picked: Picked; disabled?: boolean }) =>
  <label className="inline-flex shrink-0 cursor-pointer items-center gap-2 text-[13px]"><TickAll picked={picked} disabled={disabled} /><span className="w-20">{picked.list.length ? `${picked.list.length} selected` : 'Select all'}</span></label>;

/** The column without a width: what is left, but in a wide place only its part of it. */
const REST = '@min-[1000px]:w-[360px]';

/** How each table was sorted, until the Hub is closed. */
const kept = new Map<string, Sort | null>();

/** A list with columns: pressing the name of a column sorts by it, once more turns it around, and a third time gives the first order back.
 *  It is as wide as its place and never wider: columns say with @max-[700px]:hidden what a narrow place can do without,
 *  and in a wide one they all share what is left, so that a row is not torn in two. `of`: what was searched for; another one starts from the first page. */
export function DataTable<T>({ id, label, rows, columns, keyOf, many = 50, of = '', first = null, mark, picked, empty = 'Nothing here.' }:
  { id: string; label: string; rows: T[]; columns: Column<T>[]; keyOf: (row: T) => string; many?: number; of?: string; first?: Sort | null; mark?: (row: T) => string | false; /** With boxes to choose rows. */ picked?: Picked; empty?: string }) {
  const [sort, setSort] = useState<Sort | null>(kept.has(id) ? kept.get(id)! : first);
  const column = columns.find((c) => c.id === sort?.by && c.by);
  const { part, pager } = useParts(column ? sorted(rows, column.by!, sort!.down) : rows, many, `${of} ${sort?.by} ${sort?.down}`);
  const press = (c: Column<T>) => {
    const next = sort?.by !== c.id ? { by: c.id, down: !!c.biggest } : sort.down === !!c.biggest ? { by: c.id, down: !sort.down } : null;
    kept.set(id, next);
    setSort(next);
  };
  return (
    <div className="@container -mx-3">
      <table aria-label={label} className="w-full table-fixed text-left">
        <thead className="text-[13px] text-muted">
          <tr>{picked && <th scope="col" className="w-12 pb-2 pl-3"><TickAll picked={picked} /></th>}{columns.map((c) => {
            const here = column?.id === c.id ? sort! : null;
            const Sign = !here ? ChevronsUpDown : here.down ? ArrowDown : ArrowUp;
            return (
              <th key={c.id} scope="col" aria-sort={here ? (here.down ? 'descending' : 'ascending') : c.by ? 'none' : undefined} className={cx('pb-2 pr-3 font-medium first:pl-3', c.className ?? REST, c.right && 'text-right')}>
                {c.by ? <button type="button" onClick={() => press(c)} title={`Sort by ${c.title.toLowerCase()}`} className={cx('group inline-flex max-w-full items-center gap-1 hover:text-ink', c.right && 'flex-row-reverse', here && 'font-semibold text-ink')}>
                  <span className="truncate">{c.title}</span><Sign size={13} aria-hidden className={cx('shrink-0', !here && 'opacity-40 group-hover:opacity-100')} /></button>
                  : <span className={cx('block truncate', c.quiet && 'sr-only')}>{c.title}</span>}
              </th>
            );
          })}</tr>
        </thead>
        <tbody>
          {part.map((row) => (
            <tr key={keyOf(row)} className={cx('border-t border-line', mark?.(row))}>
              {picked && <td className="py-2 pl-3">{picked.can(keyOf(row)) && <Tick name={`Select ${keyOf(row)}`} on={picked.has(keyOf(row))} onChange={() => picked.toggle(keyOf(row))} />}</td>}
              {columns.map((c) => <td key={c.id} className={cx('py-2 pr-3 align-middle first:pl-3 [&>button]:align-middle', c.className ?? REST, c.right && 'text-right tabular-nums')}>{c.cell(row)}</td>)}
            </tr>
          ))}
        </tbody>
      </table>
      {!rows.length && <p className="border-t border-line py-6 text-center text-muted">{empty}</p>}
      {pager && <div className="px-3">{pager}</div>}
    </div>
  );
}

/** Switches everything that is shown, on all its pages. */
export function AllSwitches({ rows, onSwitch, disabled }: { rows: { id: string; on: boolean }[]; onSwitch: (ids: string[], on: boolean) => void; disabled?: boolean }) {
  const off = rows.filter((r) => !r.on);
  const on = rows.filter((r) => r.on);
  return (
    <span className="inline-flex shrink-0 gap-2">
      <Button disabled={disabled || !off.length} title={`Turns on the ${off.length} shown that are off`} onClick={() => onSwitch(off.map((r) => r.id), true)}>Enable all</Button>
      <Button disabled={disabled || !on.length} title={`Turns off the ${on.length} shown that are on`} onClick={() => onSwitch(on.map((r) => r.id), false)}>Disable all</Button>
    </span>
  );
}

/** Filters that are pressed in and out, any number of them. */
export function Filters<T extends string>({ label, options, value, onChange }: { label: string; options: { id: T; name: string; count?: number; title?: string }[]; value: T[]; onChange: (next: T[]) => void }) {
  return (
    <div role="group" aria-label={label} className="flex flex-wrap gap-1.5">
      {options.map((o) => {
        const on = value.includes(o.id);
        return (
          <button key={o.id} type="button" aria-pressed={on} title={o.title} onClick={() => onChange(on ? value.filter((v) => v !== o.id) : [...value, o.id])}
            className={cx('rounded-full border px-3 py-1 text-[13px] transition', on ? 'border-accent bg-accent font-semibold text-on-accent' : 'border-line bg-raised text-muted hover:text-ink')}>
            {o.name}{o.count !== undefined && <span className="ml-1.5 tabular-nums opacity-75">{o.count}</span>}
          </button>
        );
      })}
    </div>
  );
}
