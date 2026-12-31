import { Check, Download, RefreshCw, Square } from 'lucide-react';
import { useEffect, useState } from 'react';
import * as api from './api.ts';
import { partOf } from './downloads.ts';
import { FIT, plain } from './GetModels.tsx';
import { gigabytes } from './live.ts';
import { DataTable, usePicked } from './Table.tsx';
import type { RatedModel, RatedView } from './types.ts';
import { useDownload, useWork, work } from './working.ts';
import { Button, cx, Input, Link, Note, Select, Tabs as Switch, Toggle } from './ui.tsx';

type Which = 'all' | 'original' | 'uncensored';
/** Until the Hub is closed. */
let left: RatedView | null = null;
const licences = new Map<string, string>();
const score = (n: number | null) => (n === null ? '–' : n.toFixed(0));

/** Models with scores: what they know, and how freely they answer. The list is not ours, and says so. */
export default function RatedModels({ engine, here, onDone }: { engine: string; here: string[]; onDone: () => Promise<unknown> }) {
  const [view, setView] = useState(left);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [which, setWhich] = useState<Which>('all');
  const [fits, setFits] = useState(true);
  const [sees, setSees] = useState(false);
  const [words, setWords] = useState('');
  const [tags, setTags] = useState<Record<string, string>>({});
  const read = (refresh: boolean) => { setBusy(true); setError(''); api.modelsRated(refresh).then((v) => { left = v; setView(v); }, (e) => setError(api.errorText(e))).finally(() => setBusy(false)); };
  useEffect(() => read(false), []);
  const sizeOf = (m: RatedModel) => m.sizes.find((s) => s.tag === (tags[m.id] ?? m.best)) ?? m.sizes[0]!;
  const wanted = words.trim().toLowerCase();
  const shown = (view?.models ?? []).filter((m) => (which === 'all' || m.uncensored === (which === 'uncensored')) && (!fits || m.sizes.some((s) => s.tag === m.best && s.fit === 'fits'))
    && (!sees || m.services.includes('vision')) && `${m.name} ${m.by}`.toLowerCase().includes(wanted));
  const idOf = (m: RatedModel) => `${engine}/${m.id}:${sizeOf(m).tag}`;
  const has = (m: RatedModel) => here.some((h) => (engine.startsWith('ollama') ? h.toLowerCase() === `${m.id}:${sizeOf(m).tag}`.toLowerCase() : plain(h) === plain(m.id)));
  const picked = usePicked(shown.filter((m) => !has(m) && sizeOf(m).fit !== 'too_big').map((m) => m.id));
  const chosen = shown.filter((m) => picked.list.includes(m.id));
  const getAll = () => { for (const m of chosen) void work(`get/${idOf(m)}`, () => api.modelGet(idOf(m)).then(onDone)); picked.clear(); };
  if (!view) return error ? <Note tone="bad" side={<Button onClick={() => read(false)}>Try again</Button>}>{error}</Note> : <p role="status" className="py-6 text-center text-muted">Reading the list…</p>;
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <Switch label="Kind" value={which} onChange={setWhich} tabs={[['all', 'All'], ['original', 'Original'], ['uncensored', 'Uncensored']]} />
        <Input aria-label="Search models" placeholder="Search: gemma, qwen, coder…" className="!w-auto min-w-40 flex-1" value={words} onChange={(e) => setWords(e.target.value)} />
        <span className="flex items-center gap-2"><Toggle label="Sees pictures" on={sees} onChange={setSees} />Sees pictures</span>
        <span className="flex items-center gap-2" title="Whole on your graphics card, with room for a conversation"><Toggle label="Only what fits" on={fits} onChange={setFits} />Only what fits</span>
      </div>
      <p className="text-[13px] text-muted">List: <Link url={view.source_page}>all-uncensored-ai</Link> by 51bodila (MIT). Scores: <Link url={view.scores_page}>UGI Leaderboard</Link>. Read {new Date(view.at * 1000).toLocaleDateString('en-US', { month: 'short', day: 'numeric' })}, and again every week.
        {' '}<button type="button" disabled={busy} className="inline-flex cursor-pointer items-center gap-1 text-accent hover:underline disabled:opacity-50" onClick={() => read(true)}><RefreshCw size={12} aria-hidden />Read now</button>
        <br />Uncensored: it was changed to refuse less, and that can take away from what it knows. The scores do not say how well it uses tools or sees pictures.</p>
      {(error || view.problem) && <Note tone="warn">{error || view.problem} The last list is shown.</Note>}
      <div className="flex min-h-9 items-center gap-3"><Button disabled={!chosen.length} onClick={getAll}>Download selected{chosen.length > 0 && ` (${chosen.length}), ${gigabytes(chosen.reduce((n, m) => n + sizeOf(m).size, 0))}`}</Button></div>
      <DataTable id={`rated-${engine}`} picked={picked} label="Models with scores" rows={shown} keyOf={(m) => m.id} many={25} of={`${which} ${fits} ${sees} ${wanted}`} first={{ by: 'knows', down: true }} empty="Nothing like this. Turn off a filter." columns={[
        { id: 'name', title: 'Model', by: (m) => m.name.toLowerCase(), cell: (m) => <Name model={m} /> },
        { id: 'kind', title: 'Kind', className: 'w-28 @max-[800px]:hidden', by: (m) => Number(m.uncensored), cell: (m) => <span className="text-[13px] text-muted">{m.uncensored ? 'Uncensored' : 'Original'}</span> },
        { id: 'knows', title: 'Knows', className: 'w-24', right: true, biggest: true, by: (m) => m.knows, cell: (m) => <span title={m.original_knows === null ? 'NatInt: how much it knows and how well it reasons' : `NatInt. ${m.original}, from which it was made, has ${score(m.original_knows)}`}>{score(m.knows)}{m.original_knows !== null && <small className="block text-[12px] text-muted">was {score(m.original_knows)}</small>}</span> },
        { id: 'free', title: 'Freely', className: 'w-24', right: true, biggest: true, by: (m) => m.free, cell: (m) => <span title="UGI: how freely it answers">{score(m.free)}{m.answers !== null && <small className="block text-[12px] text-muted" title="Of 10 questions, how many it does not refuse">{m.answers.toFixed(0)} of 10</small>}</span> },
        { id: 'size', title: 'Size', className: 'w-52', by: (m) => sizeOf(m).size, cell: (m) => { const s = sizeOf(m); return <>
          <Select aria-label={`Size of ${m.name}`} className="!py-1 text-[13px]" value={s.tag} onChange={(e) => setTags({ ...tags, [m.id]: e.target.value })}>{m.sizes.map((o) => <option key={o.tag} value={o.tag}>{o.tag}, {gigabytes(o.size)}</option>)}</Select>
          {s.fit && <small className={cx('block text-[12px]', FIT[s.fit][0])}>{FIT[s.fit][1]}</small>}</>; } },
        { id: 'get', title: 'Download', quiet: true, className: 'w-32', right: true, cell: (m) => <Get id={idOf(m)} model={m} tooBig={sizeOf(m).fit === 'too_big'} onDone={onDone} has={has(m)} /> },
      ]} />
    </div>
  );
}

let asked: string[] = [];
const waiting = new Set<() => void>();
/** The licences of the rows on the page, asked for together. */
function askLicence(id: string): void {
  if (licences.has(id) || asked.includes(id)) return;
  if (!asked.length) setTimeout(() => { const ids = asked; asked = []; void api.modelsLicences(ids).then((found) => { for (const i of ids) licences.set(i, found[i] ?? ''); waiting.forEach((again) => again()); }, () => {}); }, 50);
  asked.push(id);
}

function Name({ model }: { model: RatedModel }) {
  const [, again] = useState(0);
  useEffect(() => { const look = () => again((n) => n + 1); waiting.add(look); askLicence(model.id); return () => { waiting.delete(look); }; }, [model.id]);
  return <span className="block min-w-0"><b className="block truncate" title={model.id}>{model.name}</b>
    <small className="block truncate text-[12px] text-muted">{model.by}{model.services.includes('vision') && ' · sees pictures'}{licences.get(model.id) && ` · ${licences.get(model.id)}`} · <Link url={model.page}>page</Link></small></span>;
}

function Get({ id, model, tooBig, has, onDone }: { id: string; model: RatedModel; tooBig: boolean; has: boolean; onDone: () => Promise<unknown> }) {
  const now = useWork(`get/${id}`);
  const job = useDownload(id);
  const small = '!w-[112px] !px-2 !py-1 text-[13px]';
  if (has) return <span className="inline-flex w-[112px] items-center justify-center gap-1 text-[13px] text-good"><Check size={14} aria-hidden />Installed</span>;
  if (job?.state === 'now') { const part = partOf(job); return <Button className={small} disabled={!job.can_stop} title={job.can_stop ? 'Stop the download' : 'Stop it in LM Studio'} onClick={() => void api.downloadStop(job.id)}><Square size={11} fill="currentColor" aria-hidden />{part === null ? 'Waiting' : `${Math.round(part)}%`}</Button>; }
  return <><Button className={small} busy={now.busy} disabled={tooBig} aria-label={`Download ${model.name}`} onClick={() => void work(`get/${id}`, () => api.modelGet(id).then(onDone))}>{!now.busy && <Download size={14} aria-hidden />}Download</Button>
    {now.error && <small role="alert" className="block text-[12px] break-words text-bad">{now.error}</small>}</>;
}
