import { Check, Film, ImagePlus, Plus, Sparkles } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { isFilm, urlOf } from './files.ts';
import { cx } from './ui.tsx';
import { useDeleted } from './WorkMenu.tsx';

/** Everything made in the Playground or given to it, the newest first. */
export function useWorks(visible: boolean) {
  const [paths, setPaths] = useState<string[]>([]);
  const look = useCallback(() => api.madeList().then(setPaths, () => {}), []);
  useEffect(() => { if (visible) void look(); }, [visible, look]);
  useDeleted((path) => { kept.delete(path); setPaths((all) => all.filter((p) => p !== path)); void look(); });
  return { paths, look };
}

const kept = new Map<string, string>();
/** The file as an address to show; '' until it is read, null when it is gone. */
export function useWork(path: string, wanted = true): string | null {
  const [src, setSrc] = useState<string | null>(kept.get(path) ?? '');
  useEffect(() => {
    setSrc(kept.get(path) ?? '');
    if (!wanted || !path || kept.has(path)) return;
    let current = true;
    api.readMade(path).then((b64) => {
      const url = urlOf(path, b64);
      if (!isFilm(path)) { kept.set(path, url); if (kept.size > 80) kept.delete(kept.keys().next().value!); }
      if (current) setSrc(url);
    }, () => current && setSrc(null));
    return () => { current = false; };
  }, [path, wanted]);
  return src;
}

const tile = 'relative aspect-square w-full overflow-hidden rounded-lg border-2 bg-raised transition';
const edge = (on: boolean) => (on ? 'border-accent' : 'border-transparent hover:border-line');

export function Tile({ path, on, onPick, onAlso }: { path: string; on: boolean; onPick: () => void; onAlso?: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const watch = new IntersectionObserver((all) => { if (all.some((e) => e.isIntersecting)) { setSeen(true); watch.disconnect(); } });
    if (ref.current) watch.observe(ref.current);
    return () => watch.disconnect();
  }, []);
  const src = useWork(path, seen);
  const name = path.split(/[\\/]/).slice(-2).join(' ');
  if (src === null) return null;
  return (
    <div ref={ref} data-work={path} className="group relative">
      <button type="button" aria-pressed={on} aria-label={`${isFilm(path) ? 'Video' : 'Picture'} ${name}`} title={name} onClick={onPick} className={cx(tile, edge(on))}>
        {src && (isFilm(path) ? <video src={src} muted preload="metadata" className="h-full w-full object-cover" /> : <img src={src} alt="" className="h-full w-full object-cover" />)}
        {isFilm(path) && <span className="absolute bottom-1 left-1 rounded bg-black/60 p-0.5 text-white"><Film size={12} aria-hidden /></span>}
      </button>
      {onAlso && <button type="button" aria-label={on ? `Without ${name}` : `Use ${name} too`} title={on ? 'Leave it out' : 'Use this one too'} onClick={onAlso}
        className={cx('absolute top-1 right-1 grid size-5 place-items-center rounded-full', on ? 'bg-accent text-on-accent' : 'bg-black/60 text-white opacity-0 group-focus-within:opacity-100 group-hover:opacity-100')}>{on ? <Check size={13} aria-hidden /> : <Plus size={13} aria-hidden />}</button>}
    </div>
  );
}

/** What the next prompt works on: nothing (something new), or what is chosen here. */
export function Works({ paths, chosen, onChoose, onFiles, several, strip, className }: {
  paths: string[]; chosen: string[]; onChoose: (paths: string[]) => void; onFiles?: (files: File[]) => void; several?: boolean; className?: string;
  /** In one row, of one size. */
  strip?: boolean;
}) {
  const file = useRef<HTMLInputElement>(null);
  const words = 'flex flex-col items-center justify-center gap-1 text-[12px]';
  return (
    <div role="group" aria-label="What to work on" className={cx(strip ? 'thin flex shrink-0 gap-1.5 overflow-x-auto pb-1 *:w-[72px] *:shrink-0' : 'grid content-start gap-1.5 overflow-y-auto', className)}>
      <div><button type="button" aria-pressed={!chosen.length} onClick={() => onChoose([])} className={cx(tile, words, chosen.length ? 'border-transparent text-muted hover:border-line' : 'border-accent text-accent')}><Sparkles size={18} aria-hidden />New</button></div>
      {onFiles && <div><button type="button" onClick={() => file.current?.click()} className={cx(tile, words, 'border-transparent text-muted hover:border-line')}><ImagePlus size={18} aria-hidden />Upload</button></div>}
      {onFiles && <input ref={file} type="file" multiple={several} accept="image/png,image/jpeg,image/webp" hidden onChange={(e) => { onFiles([...(e.target.files ?? [])]); e.target.value = ''; }} />}
      {paths.map((p) => {
        const on = chosen.includes(p);
        return <Tile key={p} path={p} on={on} onPick={() => onChoose([p])} onAlso={several && chosen.length > 0 && (on || chosen.length < 10) ? () => onChoose(on ? chosen.filter((c) => c !== p) : [...chosen, p]) : undefined} />;
      })}
    </div>
  );
}
