import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { gigabytes } from './live.ts';
import { FITS } from './logic.ts';
import { download, Progress } from './Progress.tsx';
import type { ComfyView, Provider } from './types.ts';
import { Button, Card, Confirm, cx, Input, Link, Note, Toast } from './ui.tsx';

const KINDS: Record<string, string> = { portable: 'Portable', desktop: 'Comfy Desktop', old_desktop: 'Comfy Desktop, the first one', folder: 'Installed by hand' };

/** The user's own ComfyUI: which copy, what it can make, and what else it could. `onUsed` hears that it is connected. */
export default function Comfy({ onUsed }: { onUsed: (p: Provider | null) => void }) {
  const [view, setView] = useState<ComfyView | null>(null);
  const [folder, setFolder] = useState('');
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const [getting, setGetting] = useState<ComfyView['sets'][number] | null>(null);
  const file = useRef<HTMLInputElement>(null);
  const look = useCallback(() => api.comfyView().then(setView, (e) => setError(api.errorText(e))), []);
  const downloading = !!view?.jobs.some((j) => !j.problem);
  useEffect(() => {
    let current = true;
    let timer = 0;
    const again = async () => {
      if (!document.hidden) await look();
      if (current) timer = window.setTimeout(() => void again(), downloading ? 1000 : 5000);
    };
    void again();
    return () => { current = false; clearTimeout(timer); };
  }, [look, downloading]);
  const run = async (name: string, job: () => Promise<Provider | void>) => {
    setBusy(name);
    setError('');
    try { onUsed((await job()) ?? null); } catch (e) { setError(api.errorText(e)); }
    setBusy('');
    await look();
  };
  const use = (path: string) => void run(path || 'running', () => api.comfyUse(path));
  const get = (id: string) => {
    setGetting(null);
    setError('');
    // It ends when the files are there; the page shows how far it is.
    api.comfyGet(id).then(() => onUsed(null), (e) => { if (e !== 'Stopped.') setError(api.errorText(e)); }).finally(() => void look());
    setTimeout(() => void look(), 300);
  };
  if (!view) return <p role="status" className="text-muted">Looking for ComfyUI on this computer…</p>;
  const copies = view.copies.some((c) => c.folder === view.folder) || !view.folder ? view.copies : [...view.copies, { kind: 'folder', folder: view.folder }];
  return (
    <>
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
      <Card title="Your ComfyUI" side={view.running && <>
        <span className="text-[13px] text-good">● Running{view.version && `, version ${view.version}`}</span>
        <Button busy={busy === 'rest'} onClick={() => void run('rest', api.comfyRest)}>{view.ours ? 'Stop' : 'Free the memory'}</Button></>}>
        {!copies.length && <p className="mb-3 text-muted">None was found. <Link url="https://www.comfy.org/download">Get ComfyUI</Link>, installed or portable, or show where yours is.</p>}
        <ul>
          {copies.map((c) => (
            <li key={c.folder} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
              <span className="min-w-0 flex-1"><b>{KINDS[c.kind] ?? 'ComfyUI'}</b><span className="block truncate text-[13px] text-muted" title={c.folder}>{c.folder}</span></span>
              {c.folder === view.folder ? <><Button busy={busy === c.folder} disabled={!!busy} title="Turns on what was added to ComfyUI since" onClick={() => use(c.folder)}>Look for new models</Button><b className="text-accent">★ In use</b></> : <Button look={view.folder ? 'plain' : 'main'} busy={busy === c.folder} disabled={!!busy} onClick={() => use(c.folder)}>Use this one</Button>}
            </li>
          ))}
        </ul>
        <form className="mt-2 flex gap-2" onSubmit={(e) => { e.preventDefault(); if (folder.trim()) use(folder); }}>
          <Input aria-label="Another folder" placeholder="Another folder, such as D:\ComfyUI_windows_portable" value={folder} onChange={(e) => setFolder(e.target.value)} />
          <Button disabled={!!busy} onClick={() => void api.pickFolder().then((f) => f && setFolder(f))}>Choose…</Button>
          <Button type="submit" busy={!!busy && busy === folder} disabled={!folder.trim() || !!busy}>Use it</Button>
        </form>
        {view.running && !view.folder && <div className="mt-3"><Note side={<Button busy={busy === 'running'} disabled={!!busy} onClick={() => use('')}>Use what runs</Button>}>One is running now. Without its folder the Hub can use it, but cannot start it or add models.</Note></div>}
        <p className="mt-3 text-[13px] text-muted">Nothing to start: the Hub starts it without a window when a picture is asked for, and ends it after 15 quiet minutes.</p>
      </Card>
      <Card title="Get a model">
        <ul>
          {view.sets.map((s) => {
            const [fit, tone] = FITS[s.fit];
            const job = view.jobs.find((j) => j.id === s.id && !j.problem);
            return (
              <li key={s.id} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
                <span className="min-w-0 flex-1"><b>{s.name}</b><span className="block text-[13px] text-muted">{s.good_for} {s.license}. <Link url={s.page}>About it</Link></span></span>
                <span className={cx('w-36 text-right text-[13px]', { good: 'text-good', warn: 'text-warn', bad: 'text-bad' }[tone])}>{fit}</span>
                {job ? <Button className="w-52" title="Stop the download" onClick={() => void api.comfyCancel(s.id).then(look)}>Stop, {download(job.done)} of {download(job.size)}</Button>
                  : s.missing === 0 ? <b className="w-52 text-right text-good">✓ There</b>
                  : <Button className="w-52" disabled={!view.folder || s.fit === 'too_big'} onClick={() => setGetting(s)}>Get, {gigabytes(s.missing)}</Button>}
              </li>
            );
          })}
        </ul>
        {!view.folder && <p className="mt-2 text-[13px] text-muted">Choose your ComfyUI above first: the files go in its own folder.</p>}
        {view.missing.length > 0 && <p className="mt-2 text-[13px] text-warn">! {view.missing.map(([id, name]) => `${id} also needs ${name}`).join('; ')}.</p>}
      </Card>
      {view.jobs.some((j) => j.problem || !view.sets.some((x) => x.id === j.id)) && <Card title="Downloads"><div className="flex flex-col gap-2">{view.jobs.filter((j) => j.problem || !view.sets.some((x) => x.id === j.id)).map((j) => <Progress key={j.id} job={{ ...j, id: view.sets.find((s) => s.id === j.id)?.name ?? j.id }} onCancel={() => void api.comfyCancel(j.id).then(look)} />)}</div></Card>}
      <Card title="Your own workflows" side={<>
        <input ref={file} type="file" accept=".json,application/json" hidden onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = '';
          if (f) void f.text().then((text) => run('workflow', () => api.comfySaveWorkflow(f.name.replace(/\.json$/i, ''), text)));
        }} />
        <Button busy={busy === 'workflow'} onClick={() => file.current?.click()}>Add a workflow</Button></>}>
        <p className="text-[13px] text-muted">In ComfyUI choose File › Export Workflow (API). The Hub puts the words, the size and the seed in it, and it becomes a model like the others. To say yourself where the words go, write %prompt% there.</p>
        <ul>{view.workflows.map((w) => (
          <li key={w} className="flex items-center border-t border-line py-1.5"><span className="flex-1">{w}</span><Button look="quiet" aria-label={`Delete ${w}`} onClick={() => void run('delete', () => api.comfyDeleteWorkflow(w))}>Delete</Button></li>
        ))}</ul>
      </Card>
      {getting && <Confirm title={`Get ${getting.name}?`} text={`${gigabytes(getting.missing)} are downloaded from Hugging Face, checked, and put in the models folder of ${view.folder}. Licence: ${getting.license}.`}
        action="Get it" onClose={() => setGetting(null)} onConfirm={async () => get(getting.id)} />}
    </>
  );
}
