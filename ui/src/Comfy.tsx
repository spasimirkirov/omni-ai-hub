import { Blend, Clapperboard, FolderSearch, Image, Layers, Download, PanelsTopLeft, Settings2, Video, Workflow } from 'lucide-react';
import { useDownloads } from './working.ts';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import * as api from './api.ts';
import { gigabytes } from './live.ts';
import { FITS } from './logic.ts';
import { useLooking } from './looking.ts';
import { download, Progress } from './Progress.tsx';
import SetUp, { flowIn } from './GetWorkflows.tsx';
import type { FlowSource } from './types.ts';
import type { ComfyView, ModelFile, ModelFiles, Provider, SavedFlow } from './types.ts';
import { Button, Card, Confirm, cx, Input, Link, Modal, Note, Toast, Toggle } from './ui.tsx';

const KINDS: Record<string, string> = { portable: 'Portable', desktop: 'Comfy Desktop', old_desktop: 'Comfy Desktop, the first one', folder: 'Installed by hand' };
export const COMFY_STEPS: [string, string][] = [
  ['copies', 'Looking for your ComfyUI'], ['running', 'Asking whether it runs'], ['models', 'Reading its model files'],
  ['workflows', 'Reading its workflows'], ['sets', 'Comparing with what can be downloaded'],
];
export type ComfyTab = 'setup' | 'ready' | 'packs' | 'models' | 'get' | 'loras' | 'getloras' | 'image' | 'video' | 'saved';
type Side = 'portable' | 'installed';
const sideOf = (kind: string): Side => (kind === 'portable' ? 'portable' : 'installed');

/** Kept while the window lives: the page opens with it and looks again behind it. */
let known: ComfyView | null = null;

/** The user's own ComfyUI. `onUsed` hears that it is connected. */
export function useComfy(on: boolean, onUsed: (p: Provider | null) => void) {
  const [view, setView] = useState(known);
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const look = useCallback(() => api.comfyView().then((v) => { known = v; setView(v); }, (e) => setError(api.errorText(e))), []);
  const found = useLooking(() => { if (on) void look(); }, on);
  const downloading = !!view?.jobs.some((j) => !j.problem);
  useEffect(() => {
    if (!on || !view) return;
    const timer = setInterval(() => { if (!document.hidden) void look(); }, downloading ? 1000 : 5000);
    return () => clearInterval(timer);
  }, [on, !view, look, downloading]);
  const run = async (name: string, job: () => Promise<Provider | number | void>) => {
    setBusy(name);
    setError('');
    try { const got = await job(); if (typeof got !== 'number') onUsed(got ?? null); } catch (e) { setError(api.errorText(e)); }
    await look();
    setBusy('');
  };
  const get = (id: string) => {
    setError('');
    // It ends when the files are there; the page shows how far it is.
    api.comfyGet(id).then(() => onUsed(null), (e) => { if (e !== 'Stopped.') setError(api.errorText(e)); }).finally(() => void look());
    setTimeout(() => void look(), 300);
  };
  return { view, found, busy, error, setError, run, get, look, use: (folder: string) => void run(folder || 'running', () => api.comfyUse(folder)) };
}
export type ComfyState = ReturnType<typeof useComfy>;

export function comfyTabs(view: ComfyView, on: number) {
  const flows = (kind: string) => view.workflows.filter((w) => (w.kind === 'video') === (kind === 'video')).length;
  return [
    // First what is here, then where to get more.
    { id: 'setup' as const, title: 'Setup', icon: Settings2 }, { id: 'models' as const, title: 'Models', icon: Layers, count: on }, { id: 'loras' as const, title: 'LoRAs', icon: Blend },
    { id: 'image' as const, title: 'Image workflows', icon: Image, count: flows('image') }, { id: 'video' as const, title: 'Video workflows', icon: Video, count: flows('video') },
    { id: 'saved' as const, title: 'UI workflows', icon: PanelsTopLeft, count: view.saved.length },
    { id: 'get' as const, title: 'Get models', icon: Download }, { id: 'getloras' as const, title: 'Get LoRAs', icon: Download },
    { id: 'ready' as const, title: 'Get workflows', icon: Workflow }, { id: 'packs' as const, title: 'Video packs', icon: Clapperboard },
  ];
}

/** Those that are not in our list of downloads, but often there. */
const KNOWN: [RegExp, string, string][] = [
  [/flux.?3.*klein/i, 'FLUX.3 Klein', 'New pictures and changing pictures.'],
  [/^flux.?1/i, 'FLUX.1', 'New pictures. The older FLUX.'],
  [/^anima[-_]/i, 'Anima', 'Anime and drawn characters.'],
  [/wan2\.?2.*i2v.*14b/i, 'Wan 2.2 14B', 'Short videos from a picture. The big one: it takes minutes.'],
  [/^workflow\//, '', 'Your own workflow.'],
];
/** A file name says little: who it is, and what it is good for. */
export function comfyModel(view: ComfyView | null, id: string): { name: string; about: string } | null {
  const set = view?.sets.find((s) => s.missing === 0 && s.model === id);
  if (set) return { name: set.name, about: set.good_for };
  const known = KNOWN.find(([word]) => word.test(id.startsWith('workflow/') ? id : id.slice(id.lastIndexOf('/') + 1)));
  return known ? { name: known[1] || id.slice(id.indexOf('/') + 1), about: known[2] } : null;
}

const copiesOf = (view: ComfyView) => (view.copies.some((c) => c.folder === view.folder) || !view.folder ? view.copies : [...view.copies, { kind: 'folder', folder: view.folder }]);

/** Which one answers: one press goes to the other when there is only one of it. */
export function ComfySwitch({ comfy, side, onSide }: { comfy: ComfyState; side: Side; onSide: (s: Side) => void }) {
  const copies = copiesOf(comfy.view!);
  const choose = (next: Side) => {
    onSide(next);
    const [one, other] = copies.filter((c) => sideOf(c.kind) === next);
    if (one && !other && one.folder !== comfy.view!.folder) comfy.use(one.folder);
  };
  return (
    <div role="radiogroup" aria-label="Which ComfyUI" className="flex rounded-lg border border-line bg-raised p-0.5">
      {([['portable', 'Portable'], ['installed', 'Installed']] as const).map(([id, name]) => (
        <button key={id} type="button" role="radio" aria-checked={side === id} disabled={!!comfy.busy} onClick={() => choose(id)}
          className={cx('min-w-24 rounded-md px-3 py-1 text-[13px] transition', side === id ? 'bg-accent font-semibold text-on-accent' : 'text-muted hover:text-ink')}>{name}</button>
      ))}
    </div>
  );
}

/** The side of the copy in use, until the user looks at the other. */
export function useSide(view: ComfyView | null): [Side, (s: Side) => void] {
  const [side, setSide] = useState<Side | null>(null);
  const used = view && copiesOf(view).find((c) => c.folder === view.folder);
  return [side ?? sideOf(used?.kind ?? view?.copies[0]?.kind ?? 'portable'), setSide];
}

export function ComfySetup({ comfy, side }: { comfy: ComfyState; side: Side }) {
  const { busy, run, use } = comfy;
  const view = comfy.view!;
  const [folder, setFolder] = useState('');
  const copies = copiesOf(view).filter((c) => sideOf(c.kind) === side);
  return (
    <Card title={side === 'portable' ? 'Portable ComfyUI' : 'Installed ComfyUI'} side={<>
      {view.running && <span className="text-[13px] text-good">● Running{view.version && `, version ${view.version}`}</span>}
      {view.running && <Button busy={busy === 'rest'} disabled={!!busy} onClick={() => void run('rest', api.comfyRest)}>{view.ours ? 'Stop' : 'Free the memory'}</Button>}
      {side === 'portable' && <Button busy={busy === 'search'} disabled={!!busy} title="Looks in the usual folders of every disk" onClick={() => void run('search', api.comfySearch)}><FolderSearch size={15} aria-hidden />Search my disks</Button>}</>}>
      {!copies.length && <p className="mb-3 text-muted">{side === 'portable' ? 'No portable one is known yet. Search for it, or show its folder below.' : <>None is installed. <Link url="https://www.comfy.org/download">Get Comfy Desktop</Link>, or show the folder of yours below.</>}</p>}
      <ul>
        {copies.map((c) => (
          <li key={c.folder} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
            <span className="min-w-0 flex-1"><b>{KINDS[c.kind] ?? 'ComfyUI'}</b><span className="block truncate text-[13px] text-muted" title={c.folder}>{c.folder}</span></span>
            {c.folder === view.folder ? <b className="text-accent">★ In use</b> : <Button look={view.folder ? 'plain' : 'main'} busy={busy === c.folder} disabled={!!busy} onClick={() => use(c.folder)}>Use this one</Button>}
          </li>
        ))}
      </ul>
      <form className="mt-2 flex gap-2" onSubmit={(e) => { e.preventDefault(); if (folder.trim()) use(folder); }}>
        <Input aria-label="Another folder" placeholder="Another folder, such as D:\ComfyUI_windows_portable" value={folder} onChange={(e) => setFolder(e.target.value)} />
        <Button disabled={!!busy} onClick={() => void api.pickFolder().then((f) => f && setFolder(f))}>Choose…</Button>
        <Button type="submit" busy={!!busy && busy === folder} disabled={!folder.trim() || !!busy}>Use it</Button>
      </form>
      {view.running && !view.folder && <div className="mt-3"><Note side={<Button busy={busy === 'running'} disabled={!!busy} onClick={() => use('')}>Use what runs</Button>}>One is running now. Without its folder the Hub can use it, but cannot start it or add models.</Note></div>}
      {view.running && !view.ours && view.folder && <p className="mt-3 text-[13px] text-warn">! The one that runs now was not started by the Hub. It answers until you close it, whichever is chosen here.</p>}
      <p className="mt-3 text-[13px] text-muted">Nothing to start: the Hub starts it without a window when a picture is asked for, and ends it after 15 quiet minutes.</p>
    </Card>
  );
}

function Going({ files }: { files: ModelFile[] }) {
  return <>
    <p className="text-muted">These files are deleted from your disk for good, not put in the Recycle Bin:</p>
    <ul className="max-h-60 divide-y divide-line overflow-y-auto text-[13px]">{files.map((f) => <li key={f.path} className="flex gap-3 py-1.5"><span className="min-w-0 flex-1 truncate" title={f.path}>{f.name}</span>{f.kind !== 'model' && <span className="text-muted">{f.kind}</span>}<span className="tabular-nums text-muted">{fileSize(f.size)}</span></li>)}</ul>
  </>;
}
const fileSize = (bytes: number) => (bytes >= 1e9 ? gigabytes(bytes) : `${Math.max(1, Math.round(bytes / 1e6))} MB`);
const together = (files: ModelFile[]) => files.reduce((sum, f) => sum + f.size, 0);

/** Asks once and deletes these files. */
export function DeleteFiles({ title, files, note, run, onClose }: { title: string; files: ModelFile[]; note?: string; run: () => Promise<unknown>; onClose: () => void }) {
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const go = () => { setBusy(true); setError(''); run().then(onClose, (e) => { setError(api.errorText(e)); setBusy(false); }); };
  return (
    <Modal title={title} onClose={onClose}>
      <div className="flex flex-col gap-3">{error && <Note tone="bad">{error}</Note>}<Going files={files} />{note && <p className="text-[13px] text-muted">{note}</p>}</div>
      <div className="mt-4 flex justify-end gap-2"><Button onClick={onClose} data-first>Cancel</Button><Button look="danger" busy={busy} disabled={!files.length} onClick={go}>Delete, {fileSize(together(files))}</Button></div>
    </Modal>
  );
}

/** What models that are gone have left behind. */
export function LeftOver({ models }: { models: number }) {
  const [files, setFiles] = useState<ModelFile[]>([]);
  const [asking, setAsking] = useState(false);
  const look = () => api.comfyLeftOver().then(setFiles, () => setFiles([]));
  useEffect(() => { void look(); }, [models]);
  if (!files.length) return null;
  return <>
    <Note side={<Button onClick={() => setAsking(true)}>Look and delete</Button>}>{files.length === 1 ? 'One file is' : `${files.length} files are`} left from models you do not have any more: {fileSize(together(files))}.</Note>
    {asking && <DeleteFiles title="Delete what is left over?" files={files} note="No model here and no saved workflow uses them. If you want such a model again, they are downloaded with it." run={() => api.comfyLeftOverDelete(files.map((f) => f.path)).finally(look)} onClose={() => setAsking(false)} />}
  </>;
}

/** Deletes a model from the disk, with what only it uses: LoRAs, text encoder, VAE. Every file is shown first. */
export function DeleteModel({ ids, name, onClose, onDone }: { ids: string[]; name: string; onClose: () => void; onDone: () => void }) {
  const [each, setEach] = useState<ModelFiles[] | null>(null);
  const [error, setError] = useState('');
  const [loras, setLoras] = useState(true);
  const [parts, setParts] = useState(true);
  const [busy, setBusy] = useState(false);
  const wanted = ids.join('\n');
  useEffect(() => { Promise.all(wanted.split('\n').map(api.comfyModelFiles)).then(setEach, (e) => setError(api.errorText(e))); }, [wanted]);
  const going = each && {
    files: each.flatMap((m) => m.files).filter((f, i, all) => all.findIndex((o) => o.path === f.path) === i),
    shared: [...new Set(each.flatMap((m) => m.shared))], workflows: [...new Set(each.flatMap((m) => m.workflows))],
  };
  const its = going?.files.filter((f) => f.kind === 'LoRA') ?? [];
  const others = going?.files.filter((f) => f.kind === 'text encoder' || f.kind === 'VAE') ?? [];
  const files = going?.files.filter((f) => f.kind === 'model' || (f.kind === 'LoRA' ? loras : parts)) ?? [];
  const go = async () => {
    setBusy(true);
    setError('');
    const left = new Set(files.map((f) => f.path));
    try {
      for (const [i, id] of ids.entries()) {
        // A file two of them have goes with the first.
        const its = each![i]!.files.map((f) => f.path).filter((p) => left.delete(p));
        if (its.length) await api.comfyModelDelete(id, its);
      }
      onDone();
      onClose();
    } catch (e) { setError(api.errorText(e)); setBusy(false); onDone(); }
  };
  return (
    <Modal title={`Delete ${name}?`} onClose={onClose}>
      <div className="flex min-h-32 flex-col gap-3">
        {!going && !error && <p role="status" className="m-auto text-muted">Looking for its files…</p>}
        {error && <Note tone="bad">{error}</Note>}
        {going && <>
          <Going files={files} />
          {its.length > 0 && <div className="flex items-center gap-3"><span className="flex-1">Its LoRAs too ({its.length})</span><Toggle label="Its LoRAs too" on={loras} onChange={setLoras} /></div>}
          {going.shared.length > 0 && <p className="text-[13px] text-muted">Its LoRAs stay, because {going.shared.join(', ')} can use them too.</p>}
          {going.workflows.length > 0 && <p className="text-[13px] text-warn">! These workflows need it and will stop working: {going.workflows.join(', ')}.</p>}
          {others.length > 0 ? <div className="flex items-center gap-3"><span className="flex-1">Text encoders and VAEs nothing else here uses ({others.length})</span><Toggle label="Text encoders and VAEs too" on={parts} onChange={setParts} /></div>
            : <p className="text-[13px] text-muted">Its text encoder and VAE stay: another model or workflow uses them, or may.</p>}
        </>}
      </div>
      <div className="mt-4 flex justify-end gap-2"><Button onClick={onClose} data-first>Cancel</Button>
        <Button look="danger" busy={busy} disabled={!files.length} onClick={() => void go()}>Delete{files.length > 0 && `, ${fileSize(together(files))}`}</Button></div>
    </Modal>
  );
}

export function ComfyGet({ comfy }: { comfy: ComfyState }) {
  const view = comfy.view!;
  const [getting, setGetting] = useState<ComfyView['sets'][number] | null>(null);
  const waits = new Set((useDownloads() ?? []).filter((d) => d.state === 'now' && d.waiting).map((d) => d.key));
  const others = view.jobs.filter((j) => j.problem || !view.sets.some((x) => x.id === j.id));
  const stop = (id: string) => void api.comfyCancel(id).then(comfy.look);
  return (
    <>
      <p className="mb-3 text-muted">More models, only if you want them: one for pictures is enough. “Fits” means that your graphics card can hold it. What you download appears under Models.</p>
      <ul className="divide-y divide-line rounded-2xl border border-line bg-panel px-5 py-1">
        {view.sets.map((s) => {
          const [fit, tone] = FITS[s.fit];
          const job = view.jobs.find((j) => j.id === s.id && !j.problem);
          return (
            <li key={s.id} className="flex items-center gap-3 py-2.5">
              <span className="min-w-0 flex-1"><b>{s.name}</b><span className="block text-[13px] text-muted">{s.good_for} {s.license}. <Link url={s.page}>About it</Link></span></span>
              <span className={cx('w-36 text-right text-[13px]', { good: 'text-good', warn: 'text-warn', bad: 'text-bad' }[tone])}>{fit}</span>
              {job ? <Button className="w-52" title="Stop the download" onClick={() => stop(s.id)}>{waits.has(`comfy/${s.id}`) ? 'Waits its turn. Stop' : <>Stop, {download(job.done)} of {download(job.size)}</>}</Button>
                : s.missing === 0 ? <b className="w-52 text-right text-good">✓ You have it</b>
                : <Button className="w-52" disabled={!view.folder || s.fit === 'too_big'} onClick={() => setGetting(s)}>Download, {gigabytes(s.missing)}</Button>}
            </li>
          );
        })}
      </ul>
      {!view.folder && <p className="mt-3 text-[13px] text-muted">Choose your ComfyUI under Setup first: the files go in its own folder.</p>}
      {others.length > 0 && <Card title="Downloads"><div className="flex flex-col gap-2">{others.map((j) => <Progress key={j.id} job={{ ...j, id: view.sets.find((s) => s.id === j.id)?.name ?? j.id }} onCancel={() => stop(j.id)} />)}</div></Card>}
      {getting && <Confirm title={`Get ${getting.name}?`} text={`${gigabytes(getting.missing)} are downloaded from Hugging Face, checked, and put in the models folder of ${view.folder}. Licence: ${getting.license}.`}
        action="Get it" onClose={() => setGetting(null)} onConfirm={async () => { setGetting(null); comfy.get(getting.id); }} />}
    </>
  );
}

const MAKES: Record<SavedFlow['kind'], string> = { image: 'Pictures', video: 'Videos', audio: 'Sound', '3d': '3D models', other: 'Something else' };
const Open = ({ comfy }: { comfy: ComfyState }) =>
  <Button busy={comfy.busy === 'open'} disabled={!!comfy.busy || !(comfy.view!.folder || comfy.view!.running)} title="In your browser. It stays on until you stop it under Setup." onClick={() => void comfy.run('open', api.comfyOpen)}>Open ComfyUI</Button>;

function Saved({ comfy, flows }: { comfy: ComfyState; flows: SavedFlow[] }) {
  const [chosen, setChosen] = useState<FlowSource | null>(null);
  // The Hub writes other signs in a name as "-".
  const taken = new Set(comfy.view!.workflows.map((w) => w.name));
  const plain = (name: string) => [...name].map((c) => (/[\p{L}\p{N}\-_. ]/u.test(c) ? c : '-')).join('').slice(0, 60).replace(/^[ .]+|[ .]+$/g, '');
  return (
    <><ul className="divide-y divide-line">
      {flows.map((w) => (
        <li key={w.name} className="flex items-center gap-4 py-2.5">
          <span className="min-w-0 flex-1"><b className="block truncate" title={w.name}>{w.name}</b>
            <span className="block text-[13px] text-muted">{MAKES[w.kind]} · {w.steps} nodes · {new Date(w.changed * 1000).toLocaleDateString()}</span>
            {w.lacks.length > 0 && <span className="block text-[13px] text-warn">! Not on this computer: {w.lacks.join(', ')}</span>}</span>
          {taken.has(plain(w.name)) ? <b className="text-[13px] text-good">✓ In the Hub</b>
            : w.kind === 'image' || w.kind === 'video' ? <Button busy={comfy.busy === w.name} disabled={!!comfy.busy} title="Makes a model of it. ComfyUI is started for this if it rests." onClick={() => setChosen({ from: 'saved', name: w.name })}>{w.lacks.length ? 'Get what is missing' : 'Use in the Hub'}</Button>
            : <span className="text-[13px] text-muted">Only in ComfyUI</span>}
        </li>
      ))}
    </ul>
    {chosen && <SetUp source={chosen} onClose={() => setChosen(null)} onDone={() => void comfy.run('', async () => {})} />}</>
  );
}

/** Workflows of one kind: those the Hub runs, and those that can be taken from ComfyUI. */
export function ComfyFlows({ comfy, video }: { comfy: ComfyState; video: boolean }) {
  const { view, run, busy } = comfy;
  const [chosen, setChosen] = useState<FlowSource | null>(null);
  const file = useRef<HTMLInputElement>(null);
  const what = video ? 'videos' : 'pictures';
  const mine = view!.workflows.filter((w) => (w.kind === 'video') === video);
  const saved = view!.saved.filter((w) => w.kind === (video ? 'video' : 'image'));
  return (
    <div className="flex flex-col gap-4">
      <Card title="In the Hub" side={<>
        <input ref={file} type="file" accept=".json,application/json,.png,image/png" hidden onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = '';
          if (!f) return;
          void flowIn(f).then(({ name, text, plain }) => (plain ? setChosen({ from: 'file', name, text }) : run('workflow', () => api.comfySaveWorkflow(name, text))), (e) => comfy.setError(api.errorText(e)));
        }} />
        <Button busy={busy === 'workflow'} disabled={!!busy} title="A workflow (.json), or a picture made with ComfyUI (.png), which holds its workflow" onClick={() => file.current?.click()}>Add a file</Button></>}>
        <p className="text-[13px] text-muted">Each is a model for {what}, like the others: your programs and the chat can use it. The Hub puts the words, the size and the seed in it.</p>
        {mine.length ? <ul className="mt-2">{mine.map((w) => (
          <li key={w.name} className="flex items-center border-t border-line py-1.5"><span className="flex-1">{w.name}</span><Button look="quiet" disabled={!!busy} aria-label={`Delete ${w.name}`} onClick={() => void run('delete', () => api.comfyDeleteWorkflow(w.name))}>Delete</Button></li>
        ))}</ul> : <p className="mt-3">None yet. {saved.length ? 'Take one from below.' : 'Get a ready one under Get workflows, save one in ComfyUI, or add a file.'}</p>}
        {chosen && <SetUp source={chosen} onClose={() => setChosen(null)} onDone={() => void run('', async () => {})} />}
      </Card>
      {saved.length > 0 && <Card title="Saved in your ComfyUI" side={<Open comfy={comfy} />}><Saved comfy={comfy} flows={saved} /></Card>}
    </div>
  );
}

/** Everything that is saved in the window of ComfyUI. */
export function ComfySaved({ comfy }: { comfy: ComfyState }) {
  const { saved, folder } = comfy.view!;
  return (
    <Card title="Saved in your ComfyUI" side={<Open comfy={comfy} />}>
      {saved.length ? <Saved comfy={comfy} flows={saved} />
        : <p className="text-muted">{folder ? 'Nothing is saved in this copy yet. Open ComfyUI, make a workflow and save it: it comes here by itself.' : 'Choose your ComfyUI under Setup first.'}</p>}
    </Card>
  );
}

export const ComfyError = ({ comfy }: { comfy: ComfyState }): ReactNode => comfy.error && <Toast onClose={() => comfy.setError('')}>{comfy.error}</Toast>;
