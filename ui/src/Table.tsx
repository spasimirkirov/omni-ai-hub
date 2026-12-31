import { ArrowDown, ArrowUp, ChevronsUpDown } from 'lucide-react';
import type { ReactNode } from 'react';
import { useState } from 'react';
import type { Sort } from './logic.ts';
import { sorted } from './logic.ts';
import { Button, cx, useParts } from './ui.tsx';

export interface Column<T> {
  id: string;
  title: string;
  /** What it is sorted by. Without it the column cannot be sorted. null goes last. */
  by?: (row: T) => string | number | null | undefined;
  cell: (row: T) => ReactNode;
  /** How wide it is; the columns without it share what is left. Also "max-[1000px]:hidden" for what a narrow window can do without. */
  className?: string;
  right?: boolean;
  /** A number of which the biggest is asked for first. */
  biggest?: boolean;
  /** Only read out: the column speaks for itself. */
  quiet?: boolean;
}

/** How each table was sorted, until the Hub is closed. */
const kept = new Map<string, Sort | null>();

/** A list with columns: pressing the name of a column sorts by it, once more turns it around, and a third time gives the first order back.
 *  It is as wide as its place and never wider. `of`: what was searched for; another one starts from the first page. */
export function DataTable<T>({ id, label, rows, columns, keyOf, many = 50, of = '', first = null, mark, empty = 'Nothing here.' }:
  { id: string; label: string; rows: T[]; columns: Column<T>[]; keyOf: (row: T) => string; many?: number; of?: string; first?: Sort | null; mark?: (row: T) => string | false; empty?: string }) {
  const [sort, setSort] = useState<Sort | null>(kept.has(id) ? kept.get(id)! : first);
  const column = columns.find((c) => c.id === sort?.by && c.by);
  const { part, pager } = useParts(column ? sorted(rows, column.by!, sort!.down) : rows, many, `${of} ${sort?.by} ${sort?.down}`);
  const press = (c: Column<T>) => {
    const next = sort?.by !== c.id ? { by: c.id, down: !!c.biggest } : sort.down === !!c.biggest ? { by: c.id, down: !sort.down } : null;
    kept.set(id, next);
    setSort(next);
  };
  return (
    <>
      <table aria-label={label} className="w-full table-fixed text-left">
        <thead className="text-[13px] text-muted">
          <tr>{columns.map((c) => {
            const here = column?.id === c.id ? sort! : null;
            const Sign = !here ? ChevronsUpDown : here.down ? ArrowDown : ArrowUp;
            return (
              <th key={c.id} scope="col" aria-sort={here ? (here.down ? 'descending' : 'ascending') : c.by ? 'none' : undefined} className={cx('pb-2 pr-3 font-medium last:pr-0', c.className, c.right && 'text-right')}>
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
              {columns.map((c) => <td key={c.id} className={cx('py-2 pr-3 align-middle last:pr-0 [&>button]:align-middle', c.className, c.right && 'text-right tabular-nums')}>{c.cell(row)}</td>)}
            </tr>
          ))}
        </tbody>
      </table>
      {!rows.length && <p className="border-t border-line py-6 text-center text-muted">{empty}</p>}
      {pager}
    </>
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
