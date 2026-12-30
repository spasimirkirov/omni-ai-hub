import { useEffect, useState } from 'react';
import * as api from './api.ts';
import { seconds } from './logic.ts';
import type { Doing } from './types.ts';
import { cx } from './ui.tsx';

/** What the Hub does, asked for so often while `on`. */
export function useDoings(every: number, on = true): Doing[] {
  const [list, setList] = useState<Doing[]>([]);
  useEffect(() => {
    if (!on) return;
    const look = () => { if (!document.hidden) void api.doings().then(setList, () => {}); };
    look();
    const timer = setInterval(look, every);
    return () => clearInterval(timer);
  }, [every, on]);
  return list;
}

const SIGNS = { now: ['●', 'text-accent animate-pulse'], done: ['✓', 'text-good'], failed: ['✗', 'text-warn'], stopped: ['■', 'text-muted'] } as const;

export function Step({ step, side }: { step: Pick<Doing, 'text' | 'state' | 'took_ms'>; side?: string }) {
  const [sign, look] = SIGNS[step.state];
  return (
    <li className="flex items-center gap-2 text-[13px] leading-6 text-muted">
      <span className={cx('w-3 shrink-0 text-center', look)} aria-label={step.state === 'now' ? 'Going on' : step.state === 'done' ? 'Done' : step.state === 'stopped' ? 'Stopped' : 'Did not work'}>{sign}</span>
      <span className="min-w-0 truncate" title={step.text}>{step.text}{step.state === 'now' && '…'}</span>
      <span className="shrink-0 tabular-nums">{seconds(step.took_ms)}</span>
      {side && <span className="ml-auto shrink-0">{side}</span>}
    </li>
  );
}

/** One line of the menu that is always there, so that nothing moves when it fills. */
export function DoingNow({ narrow }: { narrow?: boolean }) {
  const now = useDoings(1000).findLast((d) => d.state === 'now');
  return <p role="status" className="h-5 truncate px-2 text-[12px] text-accent" title={now?.text}>{now && (narrow ? <><span className="mx-auto mt-1 block size-2.5 animate-pulse rounded-full bg-accent" aria-hidden /><span className="sr-only">{now.text}</span></> : `${now.text}…`)}</p>;
}
