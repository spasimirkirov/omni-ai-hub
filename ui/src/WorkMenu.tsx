import { ExternalLink, FolderOpen, Trash2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { isFilm } from './files.ts';
import { Confirm, Toast } from './ui.tsx';

/** Told to every list and picture that shows it. */
const DELETED = 'work-deleted';
export const tellDeleted = (path: string) => window.dispatchEvent(new CustomEvent(DELETED, { detail: path }));
export function useDeleted(then: (path: string) => void) {
  const now = useRef(then);
  now.current = then;
  useEffect(() => {
    const hear = (e: Event) => now.current((e as CustomEvent<string>).detail);
    window.addEventListener(DELETED, hear);
    return () => window.removeEventListener(DELETED, hear);
  }, []);
}

const WIDE = 200, HIGH = 124;

/**
 * The right button: this is a program, not a web page. On something made here (data-work = its path) it opens our
 * own menu; where one writes or has marked words, the usual one with Copy and Paste stays; elsewhere nothing.
 */
export function WorkMenu() {
  const [at, setAt] = useState<{ path: string; left: number; top: number } | null>(null);
  const [asked, setAsked] = useState('');
  const [error, setError] = useState('');
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const open = (e: MouseEvent) => {
      const on = e.target instanceof Element ? e.target : null;
      const work = on?.closest<HTMLElement>('[data-work]');
      if (!work && (on?.closest('input, textarea, [contenteditable]') || !getSelection()?.isCollapsed)) return setAt(null);
      e.preventDefault();
      setAt(work ? { path: work.dataset.work!, left: Math.min(e.clientX, innerWidth - WIDE - 8), top: Math.min(e.clientY, innerHeight - HIGH - 8) } : null);
    };
    const away = (e: Event) => { if (!(e.target instanceof Node && box.current?.contains(e.target))) setAt(null); };
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') setAt(null); };
    const gone = () => setAt(null);
    window.addEventListener('contextmenu', open);
    window.addEventListener('pointerdown', away);
    window.addEventListener('wheel', away, { passive: true });
    window.addEventListener('keydown', key);
    window.addEventListener('blur', gone);
    return () => {
      window.removeEventListener('contextmenu', open);
      window.removeEventListener('pointerdown', away);
      window.removeEventListener('wheel', away);
      window.removeEventListener('keydown', key);
      window.removeEventListener('blur', gone);
    };
  }, []);
  useEffect(() => { if (at) box.current?.querySelector('button')?.focus(); }, [at]);
  const act = (work: Promise<void>) => { setAt(null); work.catch((e) => setError(api.errorText(e))); };
  const item = 'flex h-9 w-full items-center gap-2.5 rounded-lg px-2.5 text-left hover:bg-raised focus-visible:bg-raised focus:outline-none';
  const what = isFilm(asked) ? 'video' : 'picture';
  return (
    <>
      {at && (
        <div ref={box} role="menu" aria-label="What to do with it" style={{ left: at.left, top: at.top, width: WIDE }} className="fixed z-50 rounded-xl border border-line bg-panel p-1.5 text-[13px] shadow-2xl">
          <button type="button" role="menuitem" className={item} onClick={() => act(api.showMade(at.path, false))}><ExternalLink size={15} aria-hidden className="text-muted" />Open</button>
          <button type="button" role="menuitem" className={item} onClick={() => act(api.showMade(at.path, true))}><FolderOpen size={15} aria-hidden className="text-muted" />Show in folder</button>
          <button type="button" role="menuitem" className={`${item} text-bad`} onClick={() => { setAsked(at.path); setAt(null); }}><Trash2 size={15} aria-hidden />Delete</button>
        </div>
      )}
      {asked && <Confirm title={`Delete this ${what}?`} text="Its file is deleted from this computer, also from the folders of ComfyUI. This cannot be undone." action="Delete" onClose={() => setAsked('')}
        onConfirm={async () => { await api.deleteMade(asked); tellDeleted(asked); }} />}
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
    </>
  );
}
