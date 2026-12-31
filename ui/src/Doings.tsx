import { useEffect, useState } from 'react';
import * as api from './api.ts';
import { about, seconds } from './logic.ts';
import type { Doing, Progress } from './types.ts';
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

const told = (p: Progress) => {
  const part = p.parts > 1 && `part ${p.part} of ${p.parts}`;
  if (p.stage === 'loading') return [p.part > 1 || p.step ? 'Loading the next part of the model…' : 'Loading the model…', part].filter(Boolean).join(' · ');
  if (p.stage === 'finishing') return 'Putting it together…';
  return [`Step ${p.step} of ${p.steps}`, part, p.left_ms !== null && `${about(p.left_ms)} left`].filter(Boolean).join(' · ');
};

/** How far a picture or a video is. The percent is of the whole. */
export function ProgressBar({ now, className }: { now: Progress; className?: string }) {
  const known = now.percent > 0;
  return (
    <div className={cx('text-[13px] text-muted', className)}>
      <div className="mb-1 flex justify-between gap-3 tabular-nums"><span className="truncate">{told(now)}</span><span>{known && `${now.percent}%`}</span></div>
      <div role="progressbar" aria-label="How far it is" aria-valuemin={0} aria-valuemax={100} aria-valuenow={known ? now.percent : undefined} className="h-1.5 overflow-hidden rounded-full bg-raised">
        <div className={cx('h-full rounded-full bg-accent transition-[width] duration-500', now.stage !== 'making' && 'animate-pulse')} style={{ width: known ? `${now.percent}%` : '8%' }} />
      </div>
    </div>
  );
}

/** One line of the menu that is always there, so that nothing moves when it fills. */
export function DoingNow({ narrow }: { narrow?: boolean }) {
  const now = useDoings(1000).findLast((d) => d.state === 'now');
  return <p role="status" className="h-5 truncate px-2 text-[12px] text-accent" title={now?.text}>{now && (narrow ? <><span className="mx-auto mt-1 block size-2.5 animate-pulse rounded-full bg-accent" aria-hidden /><span className="sr-only">{now.text}</span></> : `${now.text}…`)}</p>;
}
