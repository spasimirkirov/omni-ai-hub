import { ArrowLeft, Film, FlaskConical, Folder, Images, Trash2 } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import * as api from '../api.ts';
import { useDoings } from '../Doings.tsx';
import { isFilm } from '../files.ts';
import { fits, monthOf, inParts, wallOf } from '../library.ts';
import type { Only, Shown } from '../library.ts';
import { tellSession, titleOf } from '../Sessions.tsx';
import { useHub } from '../state.tsx';
import { Filters, PickAll, Tick, usePicked } from '../Table.tsx';
import type { Picked } from '../Table.tsx';
import type { Shelf } from '../types.ts';
import { Button, Confirm, cx, Note, Tabs, useParts } from '../ui.tsx';
import { Viewer } from '../Viewer.tsx';
import { tellDeleted, useDeleted } from '../WorkMenu.tsx';
import { useWork } from '../Works.tsx';

type View = 'folders' | 'gallery';

/** One file, read only when it comes on the screen. */
function Shot({ path, className }: { path: string; className?: string }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const watch = new IntersectionObserver((all) => { if (all.some((e) => e.isIntersecting)) { setSeen(true); watch.disconnect(); } }, { rootMargin: '300px' });
    if (ref.current) watch.observe(ref.current);
    return () => watch.disconnect();
  }, []);
  const src = useWork(path, seen);
  return (
    <span ref={ref} className={cx('relative block overflow-hidden bg-raised', className)}>
      {src && (isFilm(path) ? <video src={src} muted preload="metadata" className="h-full w-full object-cover" /> : <img src={src} alt="" className="h-full w-full object-cover" />)}
      {isFilm(path) && <span className="absolute bottom-1.5 left-1.5 rounded bg-black/60 p-1 text-white"><Film size={13} aria-hidden /></span>}
    </span>
  );
}

/** Pictures in their own shape, in rows of one height that fill the width. */
function Wall({ works, picked, onOpen }: { works: Shown[]; picked: Picked; onOpen: (path: string) => void }) {
  const HIGH = 200;
  return (
    <div className="flex flex-wrap gap-1.5">
      {works.map((w) => (
        <div key={w.path} style={{ flexGrow: w.ratio * 100, flexBasis: w.ratio * HIGH, aspectRatio: w.ratio }} className="group relative min-w-0">
        <button type="button" data-work={w.path} title={titleOf(w.of)} aria-label={`${isFilm(w.path) ? 'Video' : 'Picture'} of ${titleOf(w.of)}, ${new Date(w.at).toLocaleString('en-US')}`} onClick={() => onOpen(w.path)}
          className={cx('block h-full w-full overflow-hidden rounded-lg border-2 transition hover:border-accent focus-visible:border-accent focus:outline-none', picked.has(w.path) ? 'border-accent' : 'border-transparent')}>
          <Shot path={w.path} className="h-full w-full" />
        </button>
        <Corner picked={picked} id={w.path} name={`Select this ${isFilm(w.path) ? 'video' : 'picture'}`} className="top-2 left-2" />
        </div>
      ))}
      {/* The last row is not pulled apart. */}
      <span aria-hidden style={{ flexGrow: 100_000 }} />
    </div>
  );
}

/** Seen under the mouse, and on all of them once one is chosen. */
const Corner = ({ picked, id, name, className }: { picked: Picked; id: string; name: string; className: string }) => (
  <span className={cx('absolute flex rounded-lg bg-black/60 p-1.5 transition group-focus-within:opacity-100 group-hover:opacity-100', !picked.list.length && 'opacity-0', className)}>
    <Tick name={name} on={picked.has(id)} onChange={() => picked.toggle(id)} /></span>
);

function Card({ shelf, only, picked, onOpen, onDelete }: { shelf: Shelf; only: Only[]; picked: Picked; onOpen: () => void; onDelete: () => void }) {
  const works = shelf.works.filter((w) => fits(w, only));
  const name = titleOf(shelf);
  const front = works.slice(0, 4);
  return (
    <li className="group relative">
      <button type="button" onClick={onOpen} className={cx('block w-full rounded-2xl border bg-panel p-2 text-left transition hover:border-accent focus-visible:border-accent focus:outline-none', picked.has(shelf.id) ? 'border-accent' : 'border-line')}>
        <span className={cx('grid aspect-square gap-1 overflow-hidden rounded-xl', front.length > 1 && 'grid-cols-2', front.length > 2 && 'grid-rows-2')}>
          {front.map((w, i) => <Shot key={w.path} path={w.path} className={cx('min-h-0', front.length === 3 && i === 0 && 'row-span-2')} />)}
        </span>
        <b className="mt-2 block truncate px-1 text-[13px]" title={name}>{name}</b>
        <span className="block truncate px-1 pb-0.5 text-[12px] text-muted">{works.length} · {shelf.chat ? 'Chat' : 'Studio'} · {new Date(works[0]?.at ?? shelf.changed).toLocaleDateString('en-US', { month: 'short', day: 'numeric' })}</span>
      </button>
      <Corner picked={picked} id={shelf.id} name={`Select ${name}`} className="top-4 left-4" />
      <button type="button" aria-label={`Delete ${name}`} title="Delete" onClick={onDelete} className="absolute top-4 right-4 rounded-lg bg-black/60 p-1.5 text-white opacity-0 transition group-focus-within:opacity-100 group-hover:opacity-100 hover:text-bad"><Trash2 size={15} aria-hidden /></button>
    </li>
  );
}

/** Everything made in the Playground: by the chat or session it was made in, or all of it on one wall. */
export default function Library() {
  const { go } = useHub();
  const [shelves, setShelves] = useState<Shelf[] | null>(null);
  const [view, setView] = useState<View>(() => (localStorage.getItem('library') === 'gallery' ? 'gallery' : 'folders'));
  const [only, setOnly] = useState<Only[]>([]);
  const [inside, setInside] = useState('');
  const [big, setBig] = useState('');
  const [going, setGoing] = useState<Shelf | null>(null);
  const [many, setMany] = useState(false);
  const [error, setError] = useState('');
  const look = useCallback(() => api.library().then((all) => { setShelves(all); setError(''); }, (e) => setError(api.errorText(e))), []);
  // Many can go at once: read again when the last has gone.
  const soon = useRef(0);
  useDeleted(() => { clearTimeout(soon.current); soon.current = window.setTimeout(() => void look(), 100); });
  // Something may be ready while one looks. Its file is kept a moment after its job ends.
  const working = useDoings(2000).filter((d) => d.state === 'now').length;
  useEffect(() => {
    void look();
    const later = setTimeout(() => void look(), 2000);
    return () => clearTimeout(later);
  }, [working, look]);

  const all = shelves ?? [];
  const open = view === 'folders' ? all.find((s) => s.id === inside) : undefined;
  const wall = useMemo(() => wallOf(open ? [open] : shelves ?? [], only), [open, shelves, only]);
  const folders = all.filter((s) => s.works.some((w) => fits(w, only)));
  const of = `${view} ${inside} ${only.join()}`;
  const walls = useParts(wall, 60, of);
  const cards = useParts(folders, 24, `${view} ${only.join()}`);
  const count = (o: Only) => (open ? [open] : all).reduce((n, s) => n + s.works.filter((w) => fits(w, [o])).length, 0);
  const inFolders = view === 'folders' && !open;
  const picked = usePicked(inFolders ? folders.map((s) => s.id) : wall.map((w) => w.path));
  const at = wall.findIndex((w) => w.path === big);
  const step = (by: number) => { const next = wall[at + by]; if (next) setBig(next.path); };
  const play = (shelf: Shelf) => { go('play', shelf.chat ? 'chat' : shelf.works.every((w) => isFilm(w.path)) ? 'video' : 'images'); tellSession('open', shelf); };
  const remove = async (shelf: Shelf) => {
    await (shelf.chat ? api.deleteChat(shelf.id) : api.deleteSession(shelf.id));
    if (inside === shelf.id) setInside('');
    tellSession('deleted', shelf);
    shelf.works.forEach((w) => tellDeleted(w.path));
    await look();
  };
  const removeMany = async () => {
    try {
      if (inFolders) for (const shelf of folders.filter((s) => picked.has(s.id))) await remove(shelf);
      else for (const path of picked.list) { await api.deleteMade(path); tellDeleted(path); }
      picked.clear();
    } finally { await look(); }
  };
  const lost = inFolders ? folders.filter((s) => picked.has(s.id)).reduce((n, s) => n + s.works.length, 0) : picked.list.length;
  return (
    <div className="relative flex h-full flex-col">
      <header className="flex flex-wrap items-center gap-x-5 gap-y-2 border-b border-line px-5 py-3">
        <h1 className="text-[17px] font-semibold">Library</h1>
        <Tabs<View> label="How to show it" tabs={[['folders', 'Folders', Folder], ['gallery', 'Gallery', Images]]} value={view} onChange={(v) => { setView(v); setInside(''); setBig(''); localStorage.setItem('library', v); }} />
        <Filters<Only> label="What to show" value={only} onChange={setOnly} options={[{ id: 'pictures', name: 'Pictures', count: count('pictures') }, { id: 'videos', name: 'Videos', count: count('videos') }, { id: 'given', name: 'Uploaded', count: count('given'), title: 'What you gave to change or to begin from' }]} />
        <span className="ml-auto flex items-center gap-3"><PickAll picked={picked} /><Button disabled={!picked.list.length} onClick={() => setMany(true)}><Trash2 size={15} aria-hidden />Delete selected</Button></span>
      </header>
      {open && (
        <div className="flex items-center gap-2 border-b border-line px-5 py-2">
          <Button look="quiet" onClick={() => { setInside(''); setBig(''); }}><ArrowLeft size={15} aria-hidden />All folders</Button>
          <b className="min-w-0 flex-1 truncate" title={titleOf(open)}>{titleOf(open)}</b>
          <Button onClick={() => play(open)}><FlaskConical size={15} aria-hidden />Open in the Playground</Button>
          <Button onClick={() => setGoing(open)}><Trash2 size={15} aria-hidden />Delete</Button>
        </div>
      )}
      <div className="rolls min-h-0 flex-1 overflow-x-hidden overflow-y-auto p-5">
        {error && <Note tone="bad">{error}</Note>}
        {shelves && !(view === 'folders' && !open ? folders : wall).length && <p className="rounded-2xl border border-line bg-panel px-5 py-4 text-muted">{only.length ? 'Nothing of this kind here.' : 'Nothing yet. The pictures and videos you make in the Playground are kept here.'}</p>}
        {view === 'folders' && !open ? (
          <div className="flex flex-col gap-4"><ul aria-label="Folders" className="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-3">
            {cards.part.map((s) => <Card key={s.id} shelf={s} only={only} picked={picked} onOpen={() => setInside(s.id)} onDelete={() => setGoing(s)} />)}
          </ul>{cards.pager}</div>
        ) : (
          <div className="flex flex-col gap-4">
            {inParts(walls.part, (w) => monthOf(w.at)).map(([month, some]) => (
              <section key={month} aria-label={month}><h2 className="pb-2 text-[13px] font-semibold text-muted">{month}</h2><Wall works={some} picked={picked} onOpen={setBig} /></section>
            ))}
            {walls.pager}
          </div>
        )}
      </div>
      {big && <Viewer key={big} path={big} onClose={() => setBig('')} onBack={at > 0 ? () => step(-1) : undefined} onNext={at >= 0 && at < wall.length - 1 ? () => step(1) : undefined} />}
      {many && <Confirm title={inFolders ? `Delete ${picked.list.length} ${picked.list.length === 1 ? 'folder' : 'folders'}?` : `Delete ${lost} ${lost === 1 ? 'file' : 'files'}?`}
        text={`${inFolders ? `These chats and sessions, and all ${lost} files in them, are` : lost === 1 ? 'It is' : 'They are'} deleted from this computer, also from the folders of ComfyUI. This cannot be undone.`} action="Delete" onClose={() => setMany(false)} onConfirm={removeMany} />}
      {going && <Confirm title={`Delete “${titleOf(going)}”?`} text={`${going.chat ? 'The chat' : 'The session'} and all ${going.works.length} files in it are deleted from this computer, also from the folders of ComfyUI. This cannot be undone.`} action="Delete" onClose={() => setGoing(null)} onConfirm={() => remove(going)} />}
    </div>
  );
}
