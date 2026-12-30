import { Maximize2, Minimize2, X } from 'lucide-react';
import { createContext, useEffect, useState } from 'react';
import * as api from './api.ts';
import { isFilm } from './files.ts';
import { cx, IconButton } from './ui.tsx';
import { useWork } from './Works.tsx';
import { useDeleted } from './WorkMenu.tsx';

/** Opens a picture or a video over the place it is in. */
export const Enlarge = createContext<(path: string) => void>(() => {});

/** One picture or video as large as there is room, or over the whole monitor. `path`: a file made here, or an address with the data itself. */
export function Viewer({ path, onClose, inPlace }: { path: string; onClose?: () => void; /** It is where it always is, without a ground of its own. */ inPlace?: boolean }) {
  const data = path.startsWith('data:');
  const read = useWork(data ? '' : path);
  const src = data ? path : read;
  const [full, setFull] = useState(false);
  const whole = (on: boolean) => { setFull(on); void api.fullScreen(on).catch(() => {}); };
  useEffect(() => {
    const key = (e: KeyboardEvent) => { if (e.key !== 'Escape') return; if (full) whole(false); else onClose?.(); };
    addEventListener('keydown', key);
    return () => removeEventListener('keydown', key);
  }, [full, onClose]);
  // Never left behind with the window over the whole monitor.
  useEffect(() => (full ? () => void api.fullScreen(false).catch(() => {}) : undefined), [full]);
  useDeleted((gone) => { if (gone === path) { if (full) whole(false); onClose?.(); } });
  if (src === null) return <p className="m-auto text-muted">This file is not there any more.</p>;
  if (!src) return null;
  const look = cx('absolute inset-0 m-auto max-h-full max-w-full object-contain', !full && 'rounded-lg', !inPlace && !full && 'p-3', full && 'h-full w-full');
  return (
    <div role={inPlace ? undefined : 'dialog'} aria-label={inPlace ? undefined : 'Enlarged'} className={cx(full ? 'fixed inset-0 z-[100] bg-black' : inPlace ? 'group absolute inset-0' : 'absolute inset-0 z-30 bg-bg/95')}
      onClick={(e) => { if (e.target === e.currentTarget && !inPlace) { if (full) whole(false); else onClose?.(); } }}>
      {isFilm(path) ? <video key={path} data-work={path} controls controlsList="nofullscreen" autoPlay loop src={src} className={look} /> : <img data-work={data ? undefined : path} src={src} alt="Enlarged" className={look} onDoubleClick={() => whole(!full)} />}
      <div className={cx('absolute top-3 right-3 z-10 flex gap-1 rounded-xl bg-black/55 p-0.5 text-white transition', inPlace && !full && 'opacity-0 group-focus-within:opacity-100 group-hover:opacity-100')}>
        <IconButton icon={full ? Minimize2 : Maximize2} name={full ? 'Back from full screen' : 'Full screen'} className="!text-white" onClick={() => whole(!full)} />
        {!inPlace && <IconButton icon={X} name="Close" className="!text-white" onClick={() => { if (full) whole(false); onClose?.(); }} />}
      </div>
    </div>
  );
}
