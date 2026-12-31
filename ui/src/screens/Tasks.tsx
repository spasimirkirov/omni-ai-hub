import { Cog } from 'lucide-react';
import { useState } from 'react';
import * as api from '../api.ts';
import { ProgressBar, useDoings } from '../Doings.tsx';
import { ABILITY_ICONS } from '../icons.tsx';
import { seconds, SERVICE_LABELS } from '../logic.ts';
import { useHub } from '../state.tsx';
import type { Doing } from '../types.ts';
import { Button, Screen, Toast } from '../ui.tsx';
import { appName } from './Home.tsx';

const ENDS = { now: ['Working', 'text-accent'], done: ['✓ Done', 'text-good'], failed: ['✗ Did not work', 'text-bad'], stopped: ['■ Stopped', 'text-muted'] } as const;
const clock = (at: number) => new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });

function Line({ d, place, stop }: { d: Doing; place?: number; stop: (id: number) => void }) {
  const { all } = useHub();
  const Icon = d.kind ? ABILITY_ICONS[d.kind] : Cog;
  const [end, tone] = place ? [`${place} in the queue`, 'text-muted'] : ENDS[d.state];
  const about = d.kind ? [SERVICE_LABELS[d.kind] ?? d.kind, appName(all.apps, d.app)] : ['The Hub itself'];
  return (
    <li className="flex min-h-[60px] items-center gap-4 border-t border-line py-2 first:border-0">
      <Icon size={18} aria-hidden className="shrink-0 text-muted" />
      <span className="min-w-0 flex-1">
        <b className="block truncate" title={d.model || d.text}>{d.model || d.text}</b>
        <span className="block truncate text-[13px] text-muted">{[...about, clock(d.at)].join(' · ')}</span>
      </span>
      {d.progress && <ProgressBar now={d.progress} className="w-72 shrink-0" />}
      <span className="w-36 shrink-0 text-right text-[13px]"><b className={tone}>{end}</b><span className="block text-muted tabular-nums">{seconds(d.took_ms)}</span></span>
      <span className="flex w-20 shrink-0 justify-end">{d.state === 'now' && d.kind && <Button className="w-full" onClick={() => stop(d.id)}>Stop</Button>}</span>
    </li>
  );
}

/** What the models do now, what waits for its turn, and what was just done. */
export default function Tasks() {
  const list = useDoings(700);
  const [error, setError] = useState('');
  const stop = (id: number) => void api.doingStop(id).catch((e) => setError(api.errorText(e)));
  const now = list.filter((d) => d.state === 'now');
  const parts: [string, string, Doing[]][] = [
    ['Working now', 'Nothing is being made at the moment.', now.filter((d) => !d.waits)],
    ['Queue', 'Nothing waits.', now.filter((d) => d.waits)],
    ['Just before', 'What is ready goes here.', list.filter((d) => d.state !== 'now').slice(-15).reverse()],
  ];
  return (
    <Screen title="Active Tasks" about="What the models do now, for which program, and what waits for its turn.">
      {parts.map(([title, empty, some]) => (
        <section key={title} aria-label={title}>
          <h2 className="mb-2 text-[13px] font-semibold text-muted">{title}{title !== 'Just before' && some.length > 0 && ` · ${some.length}`}</h2>
          <ul className="rounded-2xl border border-line bg-panel px-5">
            {some.length ? some.map((d, n) => <Line key={d.id} d={d} stop={stop} {...(title === 'Queue' && { place: n + 1 })} />) : <li className="flex min-h-[60px] items-center text-muted">{empty}</li>}
          </ul>
        </section>
      ))}
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
    </Screen>
  );
}
