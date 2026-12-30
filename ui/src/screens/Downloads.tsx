import { AudioLines, Box, Ear, Package, RefreshCw } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import * as api from '../api.ts';
import { byDay, left, partOf, speed } from '../downloads.ts';
import type { Seen } from '../downloads.ts';
import { download as size } from '../Progress.tsx';
import type { Download } from '../types.ts';
import { Button, Confirm, cx, Screen, Toast } from '../ui.tsx';

/** What the Hub downloads and has downloaded, asked for so often. null = not known yet. */
export function useDownloads(every: number): [Download[] | null, () => Promise<void>] {
  const [list, setList] = useState<Download[] | null>(null);
  const look = () => api.downloads().then(setList, () => {});
  useEffect(() => {
    void look();
    const timer = setInterval(() => { if (!document.hidden) void look(); }, every);
    return () => clearInterval(timer);
  }, [every]);
  return [list, look];
}

const KINDS: Record<Download['kind'], [string, LucideIcon]> = {
  model: ['Model', Box], voice: ['Voice', AudioLines], hearing: ['Hearing', Ear], tool: ['Tool', Package], update: ['Update', RefreshCw],
};
const ENDS = { now: ['', ''], done: ['✓ Downloaded', 'text-good'], failed: ['✗ Did not work', 'text-bad'], stopped: ['■ Stopped', 'text-muted'] } as const;
const clock = (at: number) => new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });

function Line({ d, rate, act }: { d: Download; rate: number | null; act: (work: Promise<void>) => void }) {
  const [kind, Icon] = KINDS[d.kind] ?? KINDS.model;
  const part = partOf(d);
  const [end, tone] = ENDS[d.state];
  const going = d.state === 'now';
  const far = d.size ? `${size(d.done)} of ${size(d.size)}` : 'Its size is not known';
  return (
    <li className="flex min-h-[68px] items-center gap-4 border-t border-line py-2.5 first:border-0">
      <Icon size={18} aria-hidden className="shrink-0 text-muted" />
      <span className="min-w-0 flex-1">
        <b className="block truncate" title={d.name}>{d.name}</b>
        <span className="block truncate text-[13px] text-muted">{[kind, d.from, clock(d.at)].filter(Boolean).join(' · ')}</span>
        {d.problem && <span className="block text-[13px] whitespace-pre-wrap text-warn select-text">{d.problem}</span>}
      </span>
      {going ? (
        <span className="w-80 shrink-0">
          <span role="progressbar" aria-label={d.name} aria-valuemin={0} aria-valuemax={100} {...(part !== null && { 'aria-valuenow': part })} className="block h-2 overflow-hidden rounded-full bg-raised">
            <span className={cx('block h-full rounded-full bg-accent', part === null && 'animate-pulse opacity-50')} style={{ width: `${part ?? 100}%` }} />
          </span>
          <span className="mt-1 flex justify-between text-[13px] text-muted tabular-nums">
            <span>{part === 100 ? 'Checking…' : far}</span>
            <span>{rate && part !== 100 ? `${size(rate)}/s${d.size ? ` · ${left(((d.size - d.done) / rate) * 1000)}` : ''}` : ''}</span>
          </span>
        </span>
      ) : (
        <span className="w-80 shrink-0 text-right text-[13px]"><b className={tone}>{end}</b>{d.size > 0 && <span className="block text-muted tabular-nums">{d.state === 'done' ? size(d.size) : far}</span>}</span>
      )}
      <span className="flex w-28 shrink-0 justify-end">
        {going && d.can_stop && <Button className="w-full" onClick={() => act(api.downloadStop(d.id))}>Stop</Button>}
        {d.state === 'done' && d.folder && <Button className="w-full" title={d.folder} onClick={() => act(api.downloadFolder(d.id))}>Folder</Button>}
      </span>
    </li>
  );
}

export default function DownloadsScreen() {
  const [list, look] = useDownloads(700);
  const seen = useRef(new Map<number, Seen[]>());
  const [asked, setAsked] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    for (const d of list ?? []) {
      if (d.state === 'now') seen.current.set(d.id, [...(seen.current.get(d.id) ?? []), { at: Date.now(), done: d.done }].slice(-12));
    }
  }, [list]);
  const act = (work: Promise<void>) => void work.then(look, (e) => setError(api.errorText(e)));
  const over = list?.some((d) => d.state !== 'now');
  return (
    <Screen title="Downloads" about="What the Hub downloads now, and what it has downloaded: models, voices, tools and its own new versions."
      side={<Button disabled={!over} onClick={() => setAsked(true)}>Clear the history</Button>}>
      {list && !list.length && <p className="rounded-2xl border border-line bg-panel px-5 py-4 text-muted">Nothing yet. What you download from any page of the Hub is shown here.</p>}
      {byDay(list ?? []).map(([day, some]) => (
        <section key={day} aria-label={day}>
          <h2 className="mb-2 text-[13px] font-semibold text-muted">{day}</h2>
          <ul className="rounded-2xl border border-line bg-panel px-5">{some.map((d) => <Line key={d.id} d={d} rate={speed(seen.current.get(d.id) ?? [])} act={act} />)}</ul>
        </section>
      ))}
      {asked && <Confirm title="Clear the history?" text="Only this list is cleared. The downloaded files stay, and what is being downloaded goes on." action="Clear it"
        onClose={() => setAsked(false)} onConfirm={async () => { setAsked(false); act(api.downloadsClear()); }} />}
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
    </Screen>
  );
}
