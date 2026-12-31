// The small pieces every screen is made of.
import { useEffect, useId, useRef, useState } from 'react';
import type { ButtonHTMLAttributes, CSSProperties, InputHTMLAttributes, ReactNode, SelectHTMLAttributes } from 'react';
import type { LucideIcon } from 'lucide-react';
import { Check, ChevronLeft, ChevronRight, CircleAlert, Info, X } from 'lucide-react';
import * as api from './api.ts';
import type { Choice } from './logic.ts';
import { SERVICE_LABELS, steady } from './logic.ts';
import { numbers } from './pages.ts';
import type { Service } from './types.ts';

export const cx = (...names: (string | false | null | undefined)[]) => names.filter(Boolean).join(' ');

type Look = 'main' | 'plain' | 'quiet' | 'danger';
const LOOKS: Record<Look, string> = {
  main: 'bg-accent text-on-accent hover:opacity-90 font-semibold',
  plain: 'bg-raised text-ink border border-line hover:border-muted',
  quiet: 'text-accent hover:bg-raised',
  danger: 'text-bad border border-line hover:border-bad',
};
export function Button({ look = 'plain', className, busy, children, disabled, ...rest }:
  ButtonHTMLAttributes<HTMLButtonElement> & { look?: Look; busy?: boolean }) {
  return (
    <button type="button" disabled={disabled || busy} aria-busy={busy || undefined} {...rest}
      className={cx('inline-flex items-center justify-center gap-1.5 rounded-lg px-3.5 py-1.5 whitespace-nowrap transition disabled:opacity-50', LOOKS[look], className)}>
      {busy && <span className="size-3 animate-spin rounded-full border-2 border-current border-t-transparent" aria-hidden />}
      {children}
    </button>
  );
}

/** A button that is only a picture; its name is read aloud and shown on it. */
export function IconButton({ icon: Icon, name, on, className, children, ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { icon: LucideIcon; name: string; on?: boolean }) {
  return (
    <button type="button" title={name} {...rest}
      className={cx('inline-flex h-9 min-w-9 shrink-0 items-center justify-center gap-1.5 rounded-lg px-2 transition disabled:opacity-40', on ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-raised hover:text-ink', className)}>
      <Icon size={18} aria-hidden /><span className="sr-only">{name}</span>{children}
    </button>
  );
}

/** Opens above its button and closes by a click beside it or Escape. */
export function Popover({ button, children, className }: { button: (open: boolean, flip: () => void) => ReactNode; children: ReactNode | ((close: () => void) => ReactNode); className?: string }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const out = (e: PointerEvent) => { if (!ref.current?.contains(e.target as Node)) setOpen(false); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') setOpen(false); };
    document.addEventListener('pointerdown', out);
    document.addEventListener('keydown', key);
    return () => { document.removeEventListener('pointerdown', out); document.removeEventListener('keydown', key); };
  }, [open]);
  return (
    <div ref={ref} className="relative">
      {button(open, () => setOpen(!open))}
      {open && <div className={cx('absolute bottom-full left-0 z-20 mb-2 rounded-2xl border border-line bg-panel p-2 shadow-2xl', className)}>{typeof children === 'function' ? children(() => setOpen(false)) : children}</div>}
    </div>
  );
}

/** Pages by number. `more`: there are others after the last one that is known. Nothing for a single page. */
export function Pager({ at, total, more, busy, onGo, className }: { at: number; total: number; more?: boolean; busy?: boolean; onGo: (at: number) => void; className?: string }) {
  if (total < 2) return null;
  const one = 'h-9 min-w-9 rounded-lg px-2 tabular-nums transition disabled:opacity-40';
  return (
    <nav aria-label="Pages" className={cx('flex items-center justify-center gap-1', className)}>
      <IconButton icon={ChevronLeft} name="Previous page" disabled={busy || at === 0} onClick={() => onGo(at - 1)} />
      {numbers(at, total).map((n, i) => (n === 0 ? <span key={`gap${i}`} className="w-6 text-center text-muted" aria-hidden>…</span>
        : <button key={n} type="button" aria-label={`Page ${n}`} aria-current={n === at + 1 ? 'page' : undefined} disabled={busy} onClick={() => { if (n !== at + 1) onGo(n - 1); }} className={cx(one, n === at + 1 ? 'bg-accent-soft font-semibold text-accent' : 'text-muted hover:bg-raised hover:text-ink')}>{n}</button>))}
      {more && <span className="w-6 text-center text-muted" title="There are more">…</span>}
      <IconButton icon={ChevronRight} name="Next page" disabled={busy || at >= total - 1} onClick={() => onGo(at + 1)} />
    </nav>
  );
}

/** A long list by pages; another `of` (a search, a tab) begins from the first. */
export function useParts<T>(list: T[], many: number, of: string): { part: T[]; pager: ReactNode } {
  const [now, setNow] = useState({ of, at: 0 });
  const total = Math.ceil(list.length / many);
  const at = now.of === of ? Math.min(now.at, Math.max(0, total - 1)) : 0;
  return { part: list.slice(at * many, (at + 1) * many), pager: <Pager at={at} total={total} onGo={(next) => setNow({ of, at: next })} className="border-t border-line pt-3" /> };
}

const FIELD = 'w-full rounded-lg border border-line bg-bg px-3 py-2 text-ink placeholder:text-muted/70 focus:border-accent focus:outline-none';
export const Input = ({ className, ...rest }: InputHTMLAttributes<HTMLInputElement>) =>
  <input spellCheck={false} autoComplete="off" {...rest} className={cx(FIELD, className)} />;
export const Select = ({ className, ...rest }: SelectHTMLAttributes<HTMLSelectElement>) =>
  <select {...rest} className={cx(FIELD, 'pr-8', className)} />;
export function TextArea({ value, onChange, label, rows = 3, onEnter, ...rest }:
  { value: string; onChange: (v: string) => void; label: string; rows?: number; placeholder?: string; onEnter?: () => void; mono?: boolean }) {
  const { mono, ...attributes } = rest;
  return (
    <textarea {...attributes} aria-label={label} rows={rows} value={value} onChange={(e) => onChange(e.target.value)}
      onKeyDown={(e) => { if (onEnter && e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); onEnter(); } }}
      className={cx(FIELD, 'resize-y', mono && 'font-mono text-[13px]')} />
  );
}

export function Field({ label, hint, children }: { label: string; hint?: ReactNode; children: (id: string) => ReactNode }) {
  const id = useId();
  return (
    <div className="min-w-0">
      <label htmlFor={id} className="mb-1 block font-medium">{label}</label>
      {children(id)}
      {hint && <p className="mt-1 text-[13px] text-muted">{hint}</p>}
    </div>
  );
}

/** A track that is filled up to where it stands. */
export const Slider = ({ min, max, value, className, onChange, ...rest }: { min: number; max: number; step: number; value: number; disabled?: boolean; className?: string; 'aria-label': string; onChange: (value: number) => void }) =>
  <input type="range" {...rest} min={min} max={max} value={value} onChange={(e) => onChange(Number(e.target.value))} className={cx('slider', className)}
    style={{ '--at': `${(100 * (Math.min(max, Math.max(min, value)) - min)) / (max - min || 1)}%` } as CSSProperties} />;

export function Toggle({ on, onChange, label, disabled }: { on: boolean; onChange: (on: boolean) => void; label: string; disabled?: boolean }) {
  return (
    <button type="button" role="switch" aria-checked={on} aria-label={label} disabled={disabled} onClick={() => onChange(!on)}
      className={cx('relative h-5 w-9 shrink-0 rounded-full border transition disabled:opacity-50', on ? 'border-accent bg-accent' : 'border-muted bg-raised')}>
      <span className={cx('absolute top-0.5 size-3.5 rounded-full transition-all', on ? 'left-[18px] bg-on-accent' : 'left-0.5 bg-muted')} />
    </button>
  );
}

export const Card = ({ title, side, children, className }: { title?: ReactNode; side?: ReactNode; children: ReactNode; className?: string }) => (
  <section className={cx('rounded-2xl border border-line bg-panel p-5', className)}>
    {(title || side) && (
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-[15px] font-semibold">{title}</h2>
        <div className="flex items-center gap-2">{side}</div>
      </div>
    )}
    {children}
  </section>
);

/** `two`: its cards stand in two columns when the window is wide. */
/** What is being looked at, step by step, until the page can be shown whole. `found`: what the finished ones gave. */
export function Loading({ steps, found }: { steps: [string, string][]; found: Record<string, string> }) {
  return (
    <ul role="status" aria-label="Loading" className="divide-y divide-line rounded-2xl border border-line bg-panel px-5">
      {steps.map(([id, text]) => (
        <li key={id} className="flex h-12 items-center gap-3">
          {found[id] !== undefined ? <Check size={16} aria-hidden className="shrink-0 text-good" /> : <span className="size-4 shrink-0 animate-spin rounded-full border-2 border-accent border-t-transparent" aria-hidden />}
          <span className="flex-1">{text}</span><span className="text-[13px] text-muted">{found[id]}</span>
        </li>
      ))}
    </ul>
  );
}

export function Screen({ title, about, side, two, children }: { title: string; about?: ReactNode; side?: ReactNode; two?: boolean; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-4 px-6 py-5">
      <header className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-[21px] font-semibold tracking-tight">{title}</h1>
          {about && <p className="mt-0.5 max-w-[120ch] text-muted">{about}</p>}
        </div>
        <div className="flex items-center gap-2">{side}</div>
      </header>
      {two ? <div className="grid items-start gap-4 min-[1300px]:grid-cols-2">{children}</div> : children}
    </div>
  );
}

const TONES = { good: 'text-good', warn: 'text-warn', bad: 'text-bad', plain: 'text-muted' };
const SIGNS = { good: Check, warn: CircleAlert, bad: X, plain: Info };
const EDGES = { good: 'border-good/40', warn: 'border-warn/40', bad: 'border-bad/40', plain: 'border-line' };
export function Note({ tone = 'plain', children, side }: { tone?: keyof typeof TONES; children: ReactNode; side?: ReactNode }) {
  const Sign = SIGNS[tone];
  return (
    <div role={tone === 'bad' ? 'alert' : 'status'} className={cx('flex items-center gap-3 rounded-xl border bg-raised px-4 py-2.5', EDGES[tone])}>
      <Sign size={17} aria-hidden className={cx('shrink-0', TONES[tone])} />
      <div className="min-w-0 flex-1 break-words">{children}</div>
      {side && <div className="flex shrink-0 gap-2">{side}</div>}
    </div>
  );
}

/** What happened, in the corner: it is seen wherever one has scrolled to, and pushes nothing away. */
export const Toast = ({ tone = 'bad', children, onClose }: { tone?: keyof typeof TONES; children: ReactNode; onClose: () => void }) => (
  <div className="fixed right-8 bottom-8 z-20 max-h-[60vh] max-w-lg overflow-auto rounded-xl shadow-2xl">
    <Note tone={tone} side={<Button look="quiet" className="!px-1.5 !py-0" aria-label="Close this message" onClick={onClose}>✕</Button>}><span className="whitespace-pre-wrap select-text">{children}</span></Note>
  </div>
);

type Switched = { id: string; on: boolean };
type Which = 'on' | 'off' | 'all';
/** A list with switches: the tabs All, On and Off choose what is shown, and nothing moves when something is switched.
 *  One switched on the page On stays there until another tab is opened. A new `of` is another list. */
export function useSwitched<T extends Switched>(lines: T[], of: unknown, fits: (line: T) => boolean) {
  const [picked, setPicked] = useState<{ of: unknown; tab: Which } | null>(null);
  const last = useRef<{ of: unknown; lines: T[]; tab: Which; shown: Set<string> }>({ of, lines: [], tab: 'all', shown: new Set() });
  const before = last.current.of === of && last.current.lines.length ? last.current : null;
  const all = before ? steady(lines, before.lines) : lines;
  const tab = picked && picked.of === of ? picked.tab : 'all';
  const here = (l: T) => tab === 'all' || l.on === (tab === 'on');
  const kept = before?.tab === tab ? before.shown : new Set<string>();
  const shown = new Set(all.filter((l) => here(l) || kept.has(l.id)).map((l) => l.id));
  last.current = { of, lines: all, tab, shown };
  const found = all.filter(fits);
  const on = found.filter((l) => l.on).length;
  const tabs = (
    <div role="tablist" aria-label="Which ones" className="flex rounded-lg border border-line bg-raised p-0.5">
      {([['all', 'All', found.length], ['on', 'On', on], ['off', 'Off', found.length - on]] as const).map(([id, name, count]) => (
        <button key={id} type="button" role="tab" aria-selected={tab === id} onClick={() => { last.current.shown = new Set(); setPicked({ of, tab: id }); }}
          className={cx('min-w-20 rounded-md px-3 py-1 text-[13px] transition', tab === id ? 'bg-accent font-semibold text-on-accent' : 'text-muted hover:text-ink')}>
          {name} <span className="tabular-nums opacity-75">{count}</span>
        </button>
      ))}
    </div>
  );
  return { all, tab, shown: found.filter((l) => shown.has(l.id)), tabs };
}

export const Chips = ({ services }: { services: Service[] }) => (
  <span className="inline-flex flex-wrap gap-1">
    {services.map((s) => <span key={s} className="rounded bg-raised px-1.5 py-0.5 text-[12px] text-muted">{SERVICE_LABELS[s]}</span>)}
  </span>
);

export function Mark({ name }: { name: string }) {
  let hue = 0;
  for (const ch of name) hue = (hue * 31 + ch.charCodeAt(0)) % 360;
  return (
    <span aria-hidden className="grid size-8 shrink-0 place-items-center rounded-lg font-bold text-white" style={{ background: `hsl(${hue} 45% 40%)` }}>
      {(name.trim()[0] ?? '?').toUpperCase()}
    </span>
  );
}

/** A text whose addresses can be opened. */
export const Linked = ({ text }: { text: string }) => <>{text.split(/(https:\/\/[^\s,)]+)/).map((part, i) => (i % 2 ? <Link key={i} url={part}>{part.slice(8)}</Link> : part))}</>;

export const Link = ({ url, children }: { url: string; children: ReactNode }) =>
  url ? <button type="button" className="text-accent underline-offset-2 hover:underline" onClick={() => void api.openLink(url)}>{children} ↗</button> : null;

/** Copies a text, or one that is only fetched when it is needed (a key). */
export function Copy({ text, label = 'Copy', look = 'plain' }: { text: string | (() => Promise<string>); label?: string; look?: Look }) {
  const [state, setState] = useState<'idle' | 'done' | string>('idle');
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(typeof text === 'string' ? text : await text());
      setState('done');
    } catch (error) {
      setState(api.errorText(error));
    }
  };
  useEffect(() => {
    if (state === 'idle') return;
    const timer = setTimeout(() => setState('idle'), state === 'done' ? 1500 : 5000);
    return () => clearTimeout(timer);
  }, [state]);
  return (
    <Button look={look} onClick={() => void copy()} aria-live="polite">
      {state === 'idle' ? label : state === 'done' ? '✓ Copied' : <span className="text-bad">{state}</span>}
    </Button>
  );
}

export function Modal({ title, onClose, children, wide }: { title: string; onClose: () => void; children: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    // Not on ✕, where the browser puts it.
    dialog?.querySelector<HTMLElement>('input, select, textarea, [data-first]')?.focus();
  }, []);
  return (
    <dialog ref={ref} aria-label={title} onCancel={(e) => { e.preventDefault(); onClose(); }}
      className={cx('m-auto max-h-[90vh] w-[calc(100%-3rem)] overflow-auto rounded-2xl border border-line bg-panel p-5 text-ink shadow-2xl backdrop:bg-black/50', wide ? 'max-w-[1400px]' : 'max-w-[480px]')}>
      <div className="mb-4 flex items-center justify-between gap-4">
        <h2 className="text-[17px] font-semibold">{title}</h2>
        <button type="button" aria-label="Close" className="rounded px-2 text-muted hover:text-ink" onClick={onClose}>✕</button>
      </div>
      {children}
    </dialog>
  );
}

export function Confirm({ title, text, action, onClose, onConfirm }:
  { title: string; text: ReactNode; action: string; onClose: () => void; onConfirm: () => Promise<unknown> }) {
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const confirm = () => { setBusy(true); setError(''); onConfirm().then(onClose, (e) => { setError(api.errorText(e)); setBusy(false); }); };
  return (
    <Modal title={title} onClose={onClose}>
      <p className="mb-4 text-muted">{text}</p>
      {error && <Note tone="bad">{error}</Note>}
      <div className="mt-4 flex justify-end gap-2">
        <Button onClick={onClose} data-first>Cancel</Button>
        <Button look="danger" busy={busy} onClick={confirm}>{action}</Button>
      </div>
    </Modal>
  );
}

export function ModelSelect({ value, onChange, options, label, empty = 'Choose a model', id }:
  { value: string; onChange: (v: string) => void; options: Choice[]; label: string; empty?: string; id?: string }) {
  const groups = [...new Set(options.map((o) => o.group))];
  return (
    <Select id={id} aria-label={label} value={value} onChange={(e) => onChange(e.target.value)}>
      <option value="">{empty}</option>
      {value && !options.some((o) => o.id === value) && <option value={value}>{value} (missing)</option>}
      {groups.map((g) => (
        <optgroup key={g} label={g}>
          {options.filter((o) => o.group === g).map((o) => <option key={o.id} value={o.id}>{o.label}</option>)}
        </optgroup>
      ))}
    </Select>
  );
}

export function Tabs<T extends string>({ tabs, value, onChange, label, wide }: { /** All as wide as the place, in equal parts. */ wide?: boolean; tabs: [T, string, LucideIcon?][]; value: T; onChange: (v: T) => void; label: string }) {
  return (
    <div role="tablist" aria-label={label} className={cx('flex gap-1 rounded-xl border border-line p-1', wide ? 'bg-bg' : 'flex-wrap bg-panel')}>
      {tabs.map(([id, name, Icon], i) => (
        <button key={id} type="button" role="tab" aria-selected={id === value} tabIndex={id === value ? 0 : -1} onClick={() => onChange(id)}
          onKeyDown={(e) => {
            const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
            const next = tabs[(i + step + tabs.length) % tabs.length];
            if (!step || !next) return;
            onChange(next[0]);
            (e.currentTarget.parentElement?.children[tabs.indexOf(next)] as HTMLElement | undefined)?.focus();
          }}
          className={cx('inline-flex items-center gap-2 rounded-lg px-3 py-1.5 text-[13px] transition', wide && 'flex-1 justify-center', id === value ? 'bg-accent-soft font-semibold text-accent' : 'text-muted hover:bg-raised hover:text-ink')}>{Icon && <Icon size={15} aria-hidden />}{name}</button>
      ))}
    </div>
  );
}
