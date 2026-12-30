import { FolderOpen, Repeat, Square, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { isFilm, isPicture, lastFrame, readFile, sizeOf, urlOf } from './files.ts';
import { choices, count, inUse, money, seconds, SERVICE_LABELS } from './logic.ts';
import { makeFilm, makePictures, newJob, STOPPED } from './making.ts';
import { ping } from './ping.ts';
import { Viewer } from './Viewer.tsx';
import { planOf } from './wishes.ts';
import SettingsBar, { asked, tookSo, modelsFor, remember, useTakes, useWishes } from './SettingsBar.tsx';
import { asCurl } from './snippets.ts';
import { ProgressBar, Step, useDoings } from './Doings.tsx';
import { ABILITY_ICONS } from './icons.tsx';
import { useHub } from './state.tsx';
import type { Everything } from './types.ts';
import { Button, Copy, cx, Note } from './ui.tsx';
import SessionList from './Sessions.tsx';
import type { Made, StudioSession } from './studioSessions.ts';
import { Tile, useWork, Works } from './Works.tsx';
import { useDeleted } from './WorkMenu.tsx';

/** Who writes the prompts better: the chat model in use, as for every program. */
export function chatModel(all: Everything): string {
  const options = choices(all.providers, all.aliases, 'chat');
  const chosen = inUse(all.uses, 'chat')[0];
  return options.find((o) => o.id === chosen)?.id ?? '';
}

function Thumb({ path }: { path: string }) {
  const src = useWork(path);
  return !src ? null : isFilm(path) ? <video src={src} muted preload="metadata" className="size-8 rounded object-cover" /> : <img src={src} alt="" className="size-8 rounded object-cover" />;
}

/** Pictures, or videos: say what you want, for something new or for what is chosen. What was made is chosen next. */
export default function Studio({ film, visible, studio }: { film: boolean; visible: boolean; studio: StudioSession }) {
  const { paths, items: made, look, id: session } = studio;
  const { all, base, go } = useHub();
  const kind = film ? 'video' : 'images';
  const Icon = ABILITY_ICONS[kind];
  const wishes = useWishes(kind);
  const [prompt, setPrompt] = useState('');
  const [chosen, setChosen] = useState<string[]>([]);
  const [shown, setShown] = useState('');
  /** Several made at once, to choose from. */
  const [batch, setBatch] = useState<string[]>([]);
  const [note, setNote] = useState('');
  /** The session that something is being made in; another one may be looked at meanwhile. */
  const [busyIn, setBusyIn] = useState('');
  const here = !note || busyIn === session;
  const [error, setError] = useState('');
  const [better, setBetter] = useState(() => localStorage.getItem('improve') !== 'no');
  const [chooses, setChooses] = useState(() => localStorage.getItem('choose-studio') !== 'no');
  const [code, setCode] = useState<Record<string, unknown>>({});
  const job = useRef(newJob());
  const [before, setBefore] = useState(0);
  const steps = useDoings(400, !!note).filter((d) => d.id > before && (d.app === '' || d.app === 'playground'));
  const progress = steps.findLast((d) => d.state === 'now' && d.progress)?.progress;
  const waits = steps.some((d) => d.state === 'now' && d.waits);
  useEffect(() => { if (visible) setBetter(localStorage.getItem('improve') !== 'no'); }, [visible]);

  const options = modelsFor(all, kind);
  const model = options[0]?.id ?? '';
  const { takes } = useTakes(model, visible);
  const writer = chatModel(all);
  const local = !!all.providers.find((p) => model.startsWith(`${p.id}/`))?.local;
  // A provider makes videos only from words here.
  const from = film && !local ? [] : chosen;
  const change = !film && from.length > 0;
  const given = from.length > 0;
  /** How many pictures the model cannot do without. */
  const needs = takes?.model === model ? takes.pictures : 0;
  const lacking = Math.max(0, needs - from.length);
  const several = !film || needs > 1;
  // What the bar adds, for "Copy as code".
  useEffect(() => {
    if (!visible || !model) return;
    const timer = setTimeout(() => void asked(kind, model, given).then(setCode, () => {}), 300);
    return () => clearTimeout(timer);
  }, [visible, kind, model, given, wishes]);
  useEffect(() => { setChosen([]); setShown(''); setBatch([]); setError(''); }, [session]);
  const choose = (next: string[]) => { setChosen(next); setShown(next.at(-1) ?? ''); setBatch([]); setError(''); };
  useDeleted((path) => {
    setChosen((all) => all.filter((p) => p !== path));
    setBatch((all) => all.filter((p) => p !== path));
    setShown((now) => (now === path ? '' : now));
  });
  const upload = async (files: File[]) => {
    try {
      const paths_: string[] = [];
      for (const f of files.filter(isPicture)) paths_.push(await api.keepMade('uploads', session, (await readFile(f)).split(',')[1] ?? ''));
      if (!paths_.length) return;
      await look();
      choose(several ? [...(needs > 1 ? chosen : []), ...paths_].slice(-10) : paths_.slice(-1));
    } catch (e) { setError(api.errorText(e)); }
  };
  const current = useRef(session);
  current.current = session;
  const seen = useRef(visible);
  seen.current = visible;
  /** The size of what a video starts from. */
  const [like, setLike] = useState('');
  const first = film ? from[0] ?? '' : '';
  useEffect(() => {
    setLike('');
    if (!first) return;
    let still = true;
    void api.readMade(first).then(async (b64) => { const url = urlOf(first, b64); return sizeOf(isFilm(first) ? await lastFrame(url) : url); }).then((s) => { if (still) setLike(`${s.width}x${s.height}`); }, () => {});
    return () => { still = false; };
  }, [first]);
  const run = async () => {
    const words = prompt.trim();
    if (!words || note || !model) return;
    const now = newJob();
    job.current = now;
    setError('');
    setBusyIn(session);
    const began = Date.now();
    /** Heard only by one who is not looking here. */
    const call = (good: boolean) => { const away = !seen.current || current.current !== session; if (away && good) studio.isNew(session); if (away || !document.hasFocus()) ping(good); };
    setNote('Getting ready…');
    try {
      setBefore(await api.doings().then((d) => d.at(-1)?.id ?? 0, () => 0));
      const improve = better && !!writer;
      // Beside those that are on, if any were set here.
      const auto = (more: Record<string, unknown>) => (chooses && writer && takes?.loras ? { loras: Array.isArray(more.loras) ? ['auto', ...(more.loras as unknown[])] : 'auto' } : {});
      const sources: string[] = [];
      for (const path of from) { const url = urlOf(path, await api.readMade(path)); sources.push(isFilm(path) ? await lastFrame(url) : url); }
      if (now.stopped) throw new Error(STOPPED);
      let done: Omit<Made, 'path' | 'seed'> & { paths: string[]; seeds: number[] };
      if (film) {
        const start = sources[0];
        // The Hub gives it the shape of the picture.
        const more = await asked(kind, model, given);
        setNote('Beginning the video…');
        const { cost, ...rest } = await makeFilm(session, { model, prompt: words, improve, ...more, ...auto(more), ...(sources.length > 1 ? { images: sources } : start && { image: start }) }, now, (t) => setNote(`The video ${t}`));
        done = { ...rest, facts: [model, cost !== undefined && `cost $${cost}`].filter(Boolean).join(' · ') };
      } else {
        const more = await asked(kind, model, given);
        setNote(change ? 'Changing the picture…' : Number(more.n) > 1 ? `Making ${String(more.n)} pictures…` : 'Making the picture…');
        const { row, ...rest } = await makePictures(session, { model, prompt: words, improve, ...more, ...auto(more), ...(change && { images: sources.map((image_url) => ({ image_url })) }) }, change, now);
        done = { ...rest, facts: row ? [`${row.provider}/${row.model}`, seconds(row.total_ms), row.input !== null && `${count(row.input)} in / ${count(row.output)} out`, `cost ${money(row.cost_nano)}`].filter(Boolean).join(' · ') : '' };
      }
      remember(kind, done.seeds);
      if (takes?.model === model) tookSo(takes, planOf(takes, wishes, like), wishes.n, Date.now() - began);
      await studio.add(session, words, done.paths.map((path, i) => ({ path, facts: done.facts, asked: done.asked, seed: done.seeds[i] })));
      call(true);
      if (current.current !== session) return;
      setPrompt('');
      const last = done.paths.at(-1)!;
      // The next words change this picture; of several the user chooses one. A video starts from words again, unless one is chosen.
      if (film) setShown(last); else if (done.paths.length > 1) { choose([]); setBatch(done.paths); } else choose([last]);
    } catch (e) { if (!now.stopped) { setError(api.errorText(e)); call(false); } } finally { setNote(''); }
  };
  if (!options.length) return <div className="p-5"><Note side={<Button look="main" onClick={() => go('providers', kind)}>Add a provider</Button>}>No model for {SERVICE_LABELS[kind]} is on yet.</Note></div>;
  const about = made.find((m) => m.path === shown);
  const many = from.length > 1;
  const does = lacking ? (needs === 1 ? 'This model needs a picture: choose one below, or upload it' : `This model needs ${needs} pictures, ${from.length} chosen: press + on the others, in their order`)
    : film && many ? `A video from these ${from.length} pictures, in this order` : film ? (!local ? '! An online model makes videos only from words here, and one can cost a few dollars.' : from.length ? (isFilm(from[0]!) ? 'Goes on from the end of this video' : 'Starts from this picture') : 'A new video, from your words')
    : many ? `A picture out of these ${from.length}` : change ? 'Changes this picture' : 'A new picture, from your words';
  const setSeed = (seed: number) => { remember(kind, [seed]); void navigator.clipboard.writeText(String(seed)); };
  return (
    <div className="grid h-full grid-cols-[168px_minmax(0,1fr)_auto] min-[1300px]:grid-cols-[216px_minmax(0,1fr)_auto]" onPaste={(e) => { const f = [...e.clipboardData.files]; if (f.length) void upload(f); }} onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); void upload([...e.dataTransfer.files]); }}>
      <SessionList label="Sessions" add="New session" one="session" foot="Pictures and videos of a session stay together, on this computer." list={studio.list} here={session} busy={false} news={studio.news}
        gone="Everything made in it is deleted from this computer, with the pictures you gave, also from the folders of ComfyUI. This cannot be undone." onNew={() => void studio.begin()} onOpen={(id) => void studio.open(id).catch((e) => setError(api.errorText(e)))}
        onRename={(id, name) => void studio.rename(id, name).catch((e) => setError(api.errorText(e)))} onDelete={studio.remove} />
      <div className="flex min-h-0 min-w-0 flex-col gap-2 p-3">
        <div className="relative flex min-h-0 flex-1 flex-col" aria-live="polite">
          {error && <div className="absolute inset-x-0 top-0 z-10"><Note tone="bad" side={<Button look="quiet" className="!px-1.5 !py-0" aria-label="Close this message" onClick={() => setError('')}>✕</Button>}>{error}</Note></div>}
          {note && here ? <div className="m-auto flex flex-col items-center gap-3 text-muted"><span className="size-7 animate-spin rounded-full border-2 border-accent border-t-transparent" aria-hidden /><p role="status">{waits ? 'Waits for its turn: something else is being made before it.' : note}</p>{progress && <ProgressBar now={progress} className="w-80" />}{steps.length > 0 && <ul aria-label="What the Hub does">{steps.slice(-4).map((s) => <Step key={s.id} step={s} />)}</ul>}</div>
            : shown ? <Viewer key={shown} path={shown} inPlace />
            : batch.length ? <div role="group" aria-label="What was made now" className="m-auto grid max-h-full w-full max-w-[720px] grid-cols-[repeat(auto-fit,minmax(150px,1fr))] gap-2 overflow-y-auto">{batch.map((p) => <Tile key={p} path={p} on={false} onPick={() => { setChosen([p]); setShown(p); }} />)}</div>
            : <div className="m-auto flex flex-col items-center gap-3 text-muted"><Icon size={40} strokeWidth={1.2} aria-hidden /><p>{film ? 'Your video comes here.' : 'Your picture comes here.'}</p></div>}
        </div>
        <div className="flex min-h-10 items-center gap-3 text-[13px] text-muted">
          <div className="min-w-0 flex-1 select-text">
            {!note && about?.asked && <details className="relative"><summary className="cursor-pointer">The prompt it got</summary><p className="absolute bottom-full left-0 z-20 mb-1 max-h-60 max-w-xl overflow-y-auto rounded-xl border border-line bg-panel p-3 text-ink shadow-2xl">{about.asked}</p></details>}
            {!note && about && <p className="truncate" title={about.facts}>{about.facts}</p>}
            {!note && !shown && batch.length > 0 && <p>Press one to go on with it.</p>}
          </div>
          {!note && batch.length > 0 && shown && <Button look="quiet" className="!px-2 !py-1" onClick={() => { setChosen([]); setShown(''); }}>All {batch.length}</Button>}
          {!note && about?.seed !== undefined && <button type="button" title="Copies the seed. Last one, in the settings, now means this seed" onClick={() => setSeed(about.seed!)} className="inline-flex items-center gap-1 hover:text-ink"><Repeat size={13} aria-hidden />Seed {about.seed}</button>}
          <Button look="quiet" className="!px-2 !py-1 !text-muted hover:!text-ink" title="Open the folder of this session" onClick={() => void api.openMade(film ? 'videos' : 'images', session).catch((e) => setError(api.errorText(e)))}><FolderOpen size={15} aria-hidden />Folder</Button>
        </div>
        <Works strip className={cx(film && !local && 'pointer-events-none opacity-40')} paths={film ? paths : paths.filter((p) => !isFilm(p))} chosen={from} onChoose={choose} onFiles={(f) => void upload(f)} several={several} />
        <form className="rounded-2xl border border-line bg-panel p-3 shadow-lg transition focus-within:border-accent" onSubmit={(e) => { e.preventDefault(); void run(); }}>
          <div className="mb-1 flex h-8 items-center gap-2 px-1 text-[13px]">
            {from.slice(0, 5).map((p) => <Thumb key={p} path={p} />)}
            <span className={cx('min-w-0 truncate', lacking || film && !local ? 'text-warn' : 'text-muted')} title={does}>{does}</span>
            {from.length > 0 && <button type="button" title="Begin something new instead" onClick={() => choose([])} className="rounded p-1 text-muted hover:text-ink"><X size={14} aria-hidden /><span className="sr-only">Begin something new instead</span></button>}
          </div>
          <textarea aria-label="Prompt" rows={2} placeholder={film ? 'What should happen in the video?' : change ? 'What should change in the picture?' : 'What should be in the picture?'} value={prompt} onChange={(e) => setPrompt(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void run(); } }}
            className="block max-h-48 min-h-14 w-full resize-none bg-transparent px-1 text-[15px] leading-relaxed [field-sizing:content] placeholder:text-muted/70 focus:outline-none" />
          <div className="mt-2 flex items-center justify-end gap-2">
            <Copy look="quiet" label="Copy as code" text={asCurl(base, film ? '/videos' : change ? '/images/edits' : '/images/generations', { model, prompt: prompt || 'A fox in the snow', ...(better && !!writer && { improve: true }), ...code, ...(change ? { images: from.map(() => ({ image_url: 'data:image/png;base64,…' })) } : film && given && { image: 'data:image/png;base64,…' }) })} />
            {!here ? <Button className="w-32" disabled title="Something is still being made in another session. Active Tasks shows it.">Working…</Button> : note ? <Button className="w-32" onClick={() => { job.current.stopped = true; job.current.stop(); setNote('Stopping…'); }}><Square size={13} fill="currentColor" aria-hidden />Stop</Button>
              : <Button look="main" type="submit" className="w-32" disabled={!prompt.trim() || lacking > 0}>{change && !many ? 'Change it' : wishes.n > 1 && !film ? `Make ${wishes.n}` : 'Make it'}</Button>}
          </div>
        </form>
      </div>
      <SettingsBar kind={kind} place="studio" visible={visible} given={given} like={like}
        better={{ on: better, writer, set: (on) => { setBetter(on); localStorage.setItem('improve', on ? 'yes' : 'no'); } }}
        chooses={{ on: chooses, set: (on) => { setChooses(on); localStorage.setItem('choose-studio', on ? 'yes' : 'no'); }, what: 'LoRAs that fit your words', about: 'Your chat model reads what each LoRA does and adds those that fit, with their trigger words. Those you turned on stay. One for adults is never added by itself.' }} />
    </div>
  );
}
