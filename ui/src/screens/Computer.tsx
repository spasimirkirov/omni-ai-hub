import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from '../api.ts';
import EngineLive from '../EngineLive.tsx';
import { gigabytes } from '../live.ts';
import { FITS, suggested } from '../logic.ts';
import { useHub } from '../state.tsx';
import type { Fit, Local, LocalModel, LocalSettings } from '../types.ts';
import { Button, Card, Chips, Confirm, cx, Field, Input, Link, Note, Screen, Select, Toggle } from '../ui.tsx';

const BUILDS: Record<string, [string, string]> = {
  cuda: ['NVIDIA (CUDA)', 'The fastest on NVIDIA cards.'], cuda12: ['Older NVIDIA (CUDA 12)', 'For GTX cards and older drivers.'],
  vulkan: ['Any graphics card (Vulkan)', 'A small download, for AMD, Intel and NVIDIA.'], cpu: ['No graphics card', 'Only the processor. Slower, runs everywhere.'],
  metal: ['Apple silicon (Metal)', 'For Macs with an Apple chip.'],
};
const CONTEXTS = [4096, 8192, 16384, 32768, 65536, 131072, 262144];
const download = (bytes: number) => (bytes < 2 ** 30 ? `${Math.round(bytes / 2 ** 20)} MB` : gigabytes(bytes));

const FitMark = ({ fit }: { fit: Fit }) => {
  const [text, tone] = FITS[fit];
  return <span className={cx('text-[13px]', { good: 'text-good', warn: 'text-warn', bad: 'text-bad' }[tone])}>{text}</span>;
};

function Progress({ job, onCancel }: { job: Local['jobs'][number]; onCancel: () => void }) {
  const name = job.id === 'engine' ? 'The engine' : job.id;
  if (job.problem) return <Note tone="bad" side={<Button onClick={onCancel}>OK</Button>}>{name}: {job.problem}</Note>;
  const part = job.size ? Math.min(100, (100 * job.done) / job.size) : 0;
  return (
    <div className="flex items-center gap-3">
      <span className="w-52 truncate" title={name}>{name}</span>
      <div role="progressbar" aria-label={name} aria-valuenow={Math.round(part)} aria-valuemin={0} aria-valuemax={100} className="h-2 flex-1 overflow-hidden rounded-full bg-raised">
        <div className="h-full rounded-full bg-accent" style={{ width: `${part}%` }} />
      </div>
      <span className="w-40 text-right text-[13px] text-muted tabular-nums">{part >= 100 ? 'Checking…' : `${download(job.done)} of ${download(job.size)}`}</span>
      <Button look="quiet" onClick={onCancel}>Stop</Button>
    </div>
  );
}

/** What is taken, what our models hold of it, and what is left. */
function Memory({ local }: { local: Local }) {
  const held = local.models.reduce((sum, m) => [sum[0] + (m.held?.[0] ?? 0), sum[1] + (m.held?.[1] ?? 0)] as [number, number], [0, 0] as [number, number]);
  const cards = local.machine.cards;
  const bars = [
    ...cards.map((c, i) => ({ name: c.name || 'Graphics card', total: c.total, free: c.free, ours: cards.length === 1 || i === 0 ? held[0] : 0 })),
    { name: 'Memory of the computer', total: local.machine.ram_total, free: local.machine.ram_free, ours: local.machine.shared ? held[0] + held[1] : held[1] },
  ];
  return (
    <div className="grid grid-cols-2 gap-x-8 gap-y-4">
      {bars.map((b, i) => {
        const used = b.free === null ? b.ours : b.total - b.free;
        const ours = Math.min(b.ours, used);
        const width = (n: number) => ({ width: `${b.total ? (100 * n) / b.total : 0}%` });
        return (
          <div key={i}>
            <p className="mb-1 flex justify-between gap-2"><b className="truncate">{b.name}</b><span className="shrink-0 text-muted tabular-nums">{b.free === null ? gigabytes(b.total) : `${gigabytes(b.free)} free of ${gigabytes(b.total)}`}</span></p>
            <div className="flex h-2.5 overflow-hidden rounded-full bg-raised" role="img" aria-label={`Models here ${gigabytes(ours)}, other programs ${gigabytes(used - ours)}`}>
              <div className="h-full bg-accent" style={width(ours)} /><div className="h-full bg-muted/50" style={width(used - ours)} />
            </div>
            <p className="mt-1 text-[13px] text-muted">Models here {gigabytes(ours)}{b.free !== null && `, other programs ${gigabytes(used - ours)}`}</p>
          </div>
        );
      })}
    </div>
  );
}

function Versions({ local, onInstall }: { local: Local; onInstall: (id: string) => void }) {
  return (
    <ul>
      {local.builds.map((b) => (
        <li key={b.id} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
          <span className="min-w-0 flex-1"><b>{BUILDS[b.id]?.[0] ?? b.id}</b>{b.suits && <span className="ml-2 text-[13px] text-good">suits this computer</span>}<span className="block text-[13px] text-muted">{BUILDS[b.id]?.[1]}</span></span>
          <span className="text-[13px] text-muted">{download(b.size)}</span>
          {local.installed === b.id && !local.old ? <b className="w-24 text-right text-accent">★ In use</b>
            : <Button className="w-24" disabled={local.jobs.some((j) => j.id === 'engine' && !j.problem)} onClick={() => onInstall(b.id)}>Download</Button>}
        </li>
      ))}
    </ul>
  );
}

function Settings({ local, onSave, onInstall }: { local: Local; onSave: (s: LocalSettings) => Promise<boolean>; onInstall: (id: string) => void }) {
  const saved = local.settings;
  const [draft, setDraft] = useState(saved);
  const [folders, setFolders] = useState(saved.folders.join('\n'));
  const [busy, setBusy] = useState(false);
  const set = (change: Partial<LocalSettings>) => setDraft({ ...draft, ...change });
  const gb = (mb: number) => String(Math.round((mb / 1024) * 10) / 10);
  const mb = (text: string) => Math.max(0, Math.round((Number(text.replace(',', '.')) || 0) * 1024));
  const save = async () => {
    setBusy(true);
    await onSave({ ...saved, ...draft, contexts: saved.contexts, paused: saved.paused, folders: folders.split('\n') });
    setBusy(false);
  };
  return (
    <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); void save(); }}>
      <div className="grid grid-cols-2 gap-4">
        <Field label="Keep free on the graphics card (GB)" hint="For games and other programs">{(id) => <Input id={id} type="number" min="0" step="0.5" defaultValue={gb(saved.keep_card)} onChange={(e) => set({ keep_card: mb(e.target.value) })} />}</Field>
        <Field label="Keep free in the computer's memory (GB)">{(id) => <Input id={id} type="number" min="0" step="0.5" defaultValue={gb(saved.keep_ram)} onChange={(e) => set({ keep_ram: mb(e.target.value) })} />}</Field>
        <Field label="Models that are too big" hint="The sizes are estimates">{(id) => (
          <Select id={id} value={draft.care} onChange={(e) => set({ care: e.target.value as LocalSettings['care'] })}>
            <option value="careful">Refuse, and be careful</option><option value="usual">Refuse</option><option value="off">Try them anyway</option>
          </Select>)}</Field>
        <Field label="Unload a model nobody uses after">{(id) => (
          <Select id={id} value={draft.rest_minutes} onChange={(e) => set({ rest_minutes: Number(e.target.value) })}>
            {[5, 15, 30, 60, 240].map((m) => <option key={m} value={m}>{m < 60 ? `${m} minutes` : m === 60 ? '1 hour' : `${m / 60} hours`}</option>)}<option value={0}>Never</option>
          </Select>)}</Field>
        <Field label="How much a model remembers at once" hint="In tokens. More takes more memory. Coding agents want 32K or more.">{(id) => (
          <Select id={id} value={draft.context} onChange={(e) => set({ context: Number(e.target.value) })}>
            {[...new Set([...CONTEXTS, draft.context])].sort((a, b) => a - b).map((c) => <option key={c} value={c}>{c / 1024}K</option>)}
          </Select>)}</Field>
        <Field label="Save new models in" hint={<button type="button" className="text-accent hover:underline" onClick={() => void api.localOpenFolder()}>Open the folder</button>}>{(id) => <Input id={id} placeholder={local.folder} value={draft.downloads} onChange={(e) => set({ downloads: e.target.value })} />}</Field>
      </div>
      <Field label="Other folders with models (.gguf)" hint="One on each line. Nothing in them is changed or deleted.">{(id) => (
        <textarea id={id} rows={2} spellCheck={false} value={folders} onChange={(e) => setFolders(e.target.value)} className="w-full rounded-lg border border-line bg-bg px-3 py-1.5 focus:border-accent focus:outline-none" />)}</Field>
      <div><Button look="main" type="submit" busy={busy}>Save</Button></div>
      <div className="border-t border-line pt-3"><p className="mb-1 font-semibold">Versions of the engine</p><Versions local={local} onInstall={onInstall} /></div>
    </form>
  );
}

const live = (after: number | null) => api.localLive(after);

export default function Computer() {
  const { all, reload, go } = useHub();
  const [local, setLocal] = useState<Local | null>(null);
  const [error, setError] = useState('');
  const [deleting, setDeleting] = useState<LocalModel | null>(null);
  const [watching, setWatching] = useState(false);
  const jobs = useRef(0);
  const look = useCallback(async () => {
    const next = await api.localView();
    // Something was finished: programs have a new model.
    if (next.jobs.length < jobs.current) void reload();
    jobs.current = next.jobs.length;
    setLocal(next);
  }, [reload]);
  const downloading = !!local?.jobs.some((j) => !j.problem);
  useEffect(() => {
    let current = true;
    let timer = 0;
    const again = async () => {
      if (!document.hidden) await look().catch((e) => setError(api.errorText(e)));
      if (current) timer = window.setTimeout(() => void again(), downloading ? 700 : 3000);
    };
    void again();
    return () => { current = false; clearTimeout(timer); };
  }, [look, downloading]);
  // Files may have been put in the folder by hand.
  useEffect(() => { api.localRefresh().then(look).then(reload).catch((e) => setError(api.errorText(e))); }, [look, reload]);
  const run = async (job: () => Promise<unknown>) => {
    let good = true;
    await job().then(() => setError(''), (e) => { good = false; setError(api.errorText(e)); });
    await Promise.all([look().catch(() => {}), reload()]);
    return good;
  };
  if (!local) return error ? <Note tone="bad">{error}</Note> : <p role="status" className="text-muted">Looking at this computer…</p>;
  const { settings } = local;
  const install = (id: string) => void run(() => api.localInstall(id));
  const suits = local.builds.find((b) => b.suits);
  const pick = suggested(local.ready, local.machine.shared || (local.machine.cards.length > 0 && local.installed !== 'cpu'));
  const job = (id: string) => local.jobs.some((j) => j.id === id && !j.problem);
  const provider = all.providers.find((p) => p.preset === 'this-computer');
  const inUse = (id: string) => !!provider && Object.values(all.uses).some((list) => list[0] === `${provider.id}/${id}`);
  const refused = (fit: Fit) => settings.care !== 'off' && (fit === 'too_big' || fit === 'busy');
  return (
    <Screen title="This computer" about="Models that run here: free, private, and without the internet. No other program is needed."
      side={<><span className="text-[13px] text-muted">Gaming mode</span><Toggle label="Gaming mode" on={settings.paused} onChange={(paused) => void run(() => api.localSave({ ...settings, paused }))} /><Button onClick={() => go('providers')}>Back</Button></>}>
      {error && <Note tone="bad">{error}</Note>}
      {settings.paused && <Note tone="warn">Gaming mode is on: no model runs here and all the memory is free. Programs get the backup you chose, or an error.</Note>}
      {local.jobs.length > 0 && <Card title="Downloads"><div className="flex flex-col gap-2">{local.jobs.map((j) => <Progress key={j.id} job={j} onCancel={() => void run(() => api.localCancel(j.id))} />)}</div></Card>}
      {!local.installed && !job('engine') && (
        <Card title="First, the engine">
          <p className="mb-3 text-muted">It runs the models: <Link url="https://github.com/ggml-org/llama.cpp">llama.cpp</Link>, free and open source (MIT). The Hub downloads it, checks it and starts it only when a program asks for a model.</p>
          {suits && <Button look="main" onClick={() => install(suits.id)}>Download for {BUILDS[suits.id]?.[0]}, {download(suits.size)}</Button>}
          <details className="mt-3"><summary className="cursor-pointer text-muted">Other versions</summary><Versions local={local} onInstall={install} /></details>
        </Card>
      )}
      {local.old && <Note side={<Button look="main" disabled={job('engine')} onClick={() => install(local.installed!)}>Update</Button>}>There is a newer version of the engine.</Note>}
      <Card title="Memory" side={local.models.some((m) => m.state === 'loaded') && <Button onClick={() => void run(() => api.localUnload(null))}>Unload all</Button>}><Memory local={local} /></Card>
      {local.models.length > 0 && (
        <Card title="Your models">
          <ul>
            {local.models.map((m) => (
              <li key={m.id} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
                <span className="min-w-0 flex-1"><b className="block truncate" title={m.id}>{m.id}</b>
                  <span className="text-[13px] text-muted">{gigabytes(m.size)}, takes about {gigabytes(m.need)}{inUse(m.id) && <b className="ml-2 text-accent">★ In use</b>}</span></span>
                <Chips services={m.services} />
                <Select aria-label={`Memory of ${m.id}`} title="How much it remembers at once" className="!w-24" value={m.context}
                  onChange={(e) => void run(() => api.localSave({ ...settings, contexts: { ...settings.contexts, [m.id]: Number(e.target.value) } }))}>
                  {[...new Set([...CONTEXTS.filter((c) => !m.context_most || c <= m.context_most), m.context])].sort((a, b) => a - b).map((c) => <option key={c} value={c}>{Math.round(c / 1024)}K</option>)}
                </Select>
                <span className="w-44 text-right">{m.state === 'loaded' ? <span className="text-[13px] text-good">● Loaded</span> : m.state === 'loading' ? <span className="text-[13px]">Loading…</span> : <FitMark fit={m.fit} />}</span>
                <span className="w-20 text-right">{m.state === 'loaded' ? <Button look="quiet" onClick={() => void run(() => api.localUnload(m.id))}>Unload</Button>
                  : m.ours && <Button look="quiet" aria-label={`Delete ${m.id}`} onClick={() => setDeleting(m)}>Delete</Button>}</span>
              </li>
            ))}
          </ul>
          {local.installed && <p className="mt-2 text-[13px] text-muted">Nothing to start: a model is loaded when a program asks for it. Choose who answers for what under Chat, Vision and the others.</p>}
        </Card>
      )}
      {local.others.map(([name, folder]) => (
        <Note key={folder} side={<Button onClick={() => void run(() => api.localSave({ ...settings, folders: [...settings.folders, folder] }))}>Use them</Button>}>{name} keeps its models in {folder}. They can run here too, without another download.</Note>
      ))}
      {local.ready.length > 0 && (
        <Card title="Get a model" side={local.disk_free !== null && <span className="text-[13px] text-muted">{gigabytes(local.disk_free)} free on the disk</span>}>
          <ul>
            {local.ready.map((m) => (
              <li key={m.id} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
                <span className="min-w-0 flex-1"><b>{m.name}</b>{m.id === pick && <b className="ml-2 text-accent">★ Best for this computer</b>}
                  <span className="block text-[13px] text-muted">{m.about} {m.licence}. <Link url={m.page}>About it</Link></span></span>
                <span className="w-48 text-right"><FitMark fit={m.fit} /><span className="block text-[13px] text-muted">takes about {gigabytes(m.need)}</span></span>
                <Button look={m.id === pick ? 'main' : 'plain'} className="w-36" disabled={job(m.id) || (m.fit === 'too_big' && refused(m.fit))} onClick={() => void run(() => api.localGet(m.id))}>{job(m.id) ? 'Downloading' : `Get, ${download(m.size)}`}</Button>
              </li>
            ))}
          </ul>
          <p className="mt-2 text-[13px] text-muted">Any other .gguf model works too: put its file in <button type="button" className="text-accent hover:underline" onClick={() => void api.localOpenFolder()}>the folder</button>.</p>
        </Card>
      )}
      {local.installed && <Card title="What it is doing" side={<Toggle label="What it is doing" on={watching} onChange={setWatching} />}>{watching ? <EngineLive name="the engine" look={live} /> : <p className="text-muted">Speed, slots, hardware and logs, live.</p>}</Card>}
      <Card><details><summary className="cursor-pointer font-semibold">Settings</summary><div className="mt-4"><Settings key={JSON.stringify(settings)} local={local} onInstall={install} onSave={(s) => run(() => api.localSave(s))} /></div></details></Card>
      {deleting && <Confirm title={`Delete ${deleting.id}?`} text={`Its file (${gigabytes(deleting.size)}) is deleted from this computer. You can download it again.`} action="Delete" onClose={() => setDeleting(null)}
        onConfirm={async () => { await api.localDelete(deleting.id); await Promise.all([look(), reload()]); }} />}
    </Screen>
  );
}
