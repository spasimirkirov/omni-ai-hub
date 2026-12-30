// A long page: its parts one under another, and a row of pills that stays on top and jumps to them.
import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import type { LucideIcon } from 'lucide-react';
import { cx } from './ui.tsx';

export interface Part { id: string; title: string; about?: ReactNode; icon: LucideIcon; body: ReactNode; /** Under the title, on its left. */ side?: ReactNode; wide?: boolean }

export function Sections({ parts, label }: { parts: Part[]; label: string }) {
  const root = useRef<HTMLDivElement>(null);
  const [here, setHere] = useState(parts[0]?.id ?? '');
  // A click says where one is, until one scrolls by hand: the last parts may never reach the top.
  const chosen = useRef(0);
  useEffect(() => {
    const page = root.current?.closest('main');
    if (!page) return;
    const look = () => {
      if (Date.now() < chosen.current) return;
      const top = page.getBoundingClientRect().top + 120;
      const all = [...(root.current?.querySelectorAll<HTMLElement>('[data-part]') ?? [])];
      const now = all.filter((e) => e.getBoundingClientRect().top <= top).at(-1) ?? all[0];
      if (now) setHere(now.dataset.part!);
    };
    page.addEventListener('scroll', look, { passive: true });
    return () => page.removeEventListener('scroll', look);
  }, []);
  const jump = (id: string) => {
    setHere(id);
    chosen.current = Date.now() + 800;
    const calm = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    root.current?.querySelector(`[data-part="${id}"]`)?.scrollIntoView({ behavior: calm ? 'auto' : 'smooth', block: 'start' });
  };
  return (
    <div ref={root}>
      <nav aria-label={label} className="sticky top-0 z-10 -mx-8 flex flex-wrap gap-2 border-b border-line bg-bg px-8 py-3">
        {parts.map(({ id, title, icon: Icon }) => (
          <button key={id} type="button" aria-current={here === id ? 'location' : undefined} onClick={() => jump(id)}
            className={cx('inline-flex items-center gap-2 rounded-full border px-3.5 py-1.5 text-[13px] transition',
              here === id ? 'border-accent bg-accent-soft font-semibold text-accent' : 'border-line bg-panel text-muted hover:border-muted hover:text-ink')}>
            <Icon size={15} aria-hidden />{title}
          </button>
        ))}
      </nav>
      {parts.map(({ id, title, about, body, side, wide }) => (
        <section key={id} data-part={id} aria-label={title}
          className={cx('scroll-mt-16 border-b border-line py-8 last:border-0', !wide && 'grid gap-x-10 gap-y-4 min-[1100px]:grid-cols-[280px_minmax(0,1fr)]')}>
          <div className={wide ? 'mb-4 flex items-end justify-between gap-4' : ''}>
            <div>
              <h2 className="text-[16px] font-semibold">{title}</h2>
              {about && <p className="mt-1 text-[13px] leading-relaxed text-muted">{about}</p>}
            </div>
            {side && <div className={wide ? '' : 'mt-3'}>{side}</div>}
          </div>
          <div className="min-w-0">{body}</div>
        </section>
      ))}
    </div>
  );
}

/** Settings, one a line. */
export const Rows = ({ children }: { children: ReactNode }) => <div className="divide-y divide-line rounded-2xl border border-line bg-panel px-5">{children}</div>;
export function Row({ title, about, children, labelFor }: { title: ReactNode; about?: ReactNode; children?: ReactNode; labelFor?: string }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-8 gap-y-3 py-4">
      <div className="min-w-[200px] flex-1">
        {labelFor ? <label htmlFor={labelFor} className="font-medium">{title}</label> : <p className="font-medium">{title}</p>}
        {about && <div className="mt-0.5 text-[13px] text-muted">{about}</div>}
      </div>
      {children && <div className="flex shrink-0 items-center gap-3">{children}</div>}
    </div>
  );
}
