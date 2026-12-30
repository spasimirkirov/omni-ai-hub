// A screen of several parts: tabs on top, and one part at a time.
import { useState } from 'react';
import type { ReactNode } from 'react';
import type { LucideIcon } from 'lucide-react';
import { cx } from './ui.tsx';

export interface Part { id: string; title: string; about?: ReactNode; icon: LucideIcon; body: ReactNode; side?: ReactNode }

/** Where each screen was left: one comes back to it from what was opened there. */
const left = new Map<string, string>();

/** The parts of a screen, one behind each tab. */
export function Sections({ parts, label }: { parts: Part[]; label: string }) {
  const [open, setOpen] = useState(left.get(label) ?? parts[0]?.id ?? '');
  const choose = (id: string) => { left.set(label, id); setOpen(id); };
  const part = parts.find((p) => p.id === open) ?? parts[0];
  if (!part) return null;
  return (
    <Tabs label={label} tabs={parts} open={part.id} onOpen={choose}>
      {(part.about || part.side) && <div className="mb-4 flex items-center justify-between gap-4"><div className="text-muted">{part.about}</div>{part.side}</div>}
      {part.body}
    </Tabs>
  );
}

/** Pages of one screen: only the chosen one is there. */
export function Tabs<T extends string>({ label, tabs, open, onOpen, children }:
  { label: string; tabs: { id: T; title: string; icon: LucideIcon; count?: number }[]; open: T; onOpen: (id: T) => void; children: ReactNode }) {
  return (
    <>
      <div role="tablist" aria-label={label} className="sticky top-0 z-10 -mx-8 flex flex-wrap border-b border-line bg-bg px-8">
        {tabs.map(({ id, title, icon: Icon, count }) => (
          <button key={id} id={`tab-${id}`} type="button" role="tab" aria-selected={open === id} aria-controls="tab-page" onClick={() => onOpen(id)}
            className={cx('-mb-px inline-flex items-center gap-2 border-b-2 px-4 py-3 transition', open === id ? 'border-accent font-semibold text-ink' : 'border-transparent text-muted hover:text-ink')}>
            <Icon size={16} aria-hidden />{title}
            {count !== undefined && <span className="min-w-6 rounded-full bg-raised px-1.5 text-center text-[12px] font-normal text-muted tabular-nums">{count}</span>}
          </button>
        ))}
      </div>
      <div id="tab-page" className="pt-1" role="tabpanel" aria-labelledby={`tab-${open}`}>{children}</div>
    </>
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
