import { ChevronDown, Check, Cloud, Download, Film, Play, RefreshCw, Square } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { CivitaiCard } from './Civitai.tsx';
import { HuggingFaceCard } from './HuggingFace.tsx';
import { gigabytes } from './live.ts';
import { FITS, flowsFor } from './logic.ts';
import { partOf } from './downloads.ts';
import { useHub } from './state.tsx';
import { DataTable, Filters } from './Table.tsx';
import type { Download as Job, FlowPlan, FlowSource, Market, MarketFlow, Runs } from './types.ts';
import { Button, cx, Input, Link, Modal, Note, Select, Tabs, Toast, useParts } from './ui.tsx';
import { useDownloads } from './working.ts';

const size = (bytes: number) => (bytes >= 1e9 ? gigabytes(bytes) : `${Math.max(1, Math.round(bytes / 1e6))} MB`);
/** What a workflow does. */
const KINDS: Record<'videos' | 'pictures' | 'rest', [string, string][]> = {
  videos: [['text-to-video', 'Text to Video'], ['image-to-video', 'Image to Video'], ['first-last-frame', 'First + Last Frame'], ['video-edit', 'Video Editing'], ['video-upscale', 'Video Upscale'], ['interpolation', 'Frame Interpolation'],
    ['motion-transfer', 'Motion Transfer'], ['character', 'Character Replacement'], ['lip-sync', 'Lip Sync'], ['extension', 'Video Extension'], ['audio-to-video', 'Audio to Video'], ['video-other', 'Other videos']],
  pictures: [['text-to-image', 'Text to Image'], ['image-edit', 'Image Edit'], ['upscale', 'Upscale'], ['controlnet', 'ControlNet'], ['inpaint-outpaint', 'Inpaint + Outpaint'], ['image-other', 'Other pictures']],
  rest: [['audio', 'Sound and music'], ['3d', '3D'], ['other', 'Other']],
};
const EVERY = [...KINDS.videos, ...KINDS.pictures, ...KINDS.rest];
const RUNS: Record<Runs, [string, string, string]> = {
  native: ['Native GPU', 'text-good', 'Its biggest part goes whole on your graphics card.'], offload: ['GPU + RAM Offload', 'text-warn', 'It works, but slower: a part waits in the memory of the computer.'],
  unknown: ['Unknown', 'text-muted', 'Nobody says how big it is. Open it and the Hub asks for the size of every file.'], incompatible: ['Incompatible', 'text-bad', 'It needs a newer ComfyUI, or more memory than this computer has.'],
  cloud: ['Paid cloud', 'text-warn', 'It runs on somebody’s servers for money. These are hidden until you press this.'],
};
const FORMS: [string, string][] = [['gguf', 'GGUF'], ['fp8', 'FP8'], ['int8', 'INT8'], ['low-vram', 'Low VRAM']];
const SOURCES: [string, string][] = [['official', 'Official'], ['hub', 'ComfyUI Hub'], ['github', 'GitHub'], ['civitai', 'Civitai']];
const TONES = { good: 'text-good', warn: 'text-warn', bad: 'text-bad' };
const DAY = 24 * 3600;
/** Those that are being set up now, whatever page is open. */
const going = new Set<string>();

/** The workflow in a file: a .json, or a picture of ComfyUI, which keeps its workflow inside. `plain`: as its window saves it. */
export async function flowIn(file: File): Promise<{ name: string; text: string; plain: boolean }> {
  const name = file.name.replace(/\.(json|png)$/i, '');
  let text = '';
  if (/\.png$/i.test(file.name)) {
    const raw = new Uint8Array(await file.arrayBuffer());
    const view = new DataView(raw.buffer);
    // Each part: how long, its kind, what is in it, a sum. www.w3.org/TR/png-3
    for (let at = 8; at + 12 <= raw.length;) {
      const long = view.getUint32(at);
      const kind = new TextDecoder().decode(raw.subarray(at + 4, at + 8));
      if (kind === 'tEXt') { const said = new TextDecoder().decode(raw.subarray(at + 8, at + 8 + long)); if (said.startsWith('workflow\0')) text = said.slice(9); }
      at += 12 + long;
    }
    if (!text) throw new Error('There is no workflow in this picture. Only pictures saved by ComfyUI itself hold one.');
  } else text = await file.text();
  try { const flow = JSON.parse(text) as { nodes?: unknown; links?: unknown }; return { name, text, plain: Array.isArray(flow.nodes) && Array.isArray(flow.links) }; } catch { throw new Error('This file is not valid JSON'); }
}

/** Shows all that a workflow needs, and gets it with one press. `onDone` gets '' when it only went to the window of ComfyUI. */
export default function SetUp({ source, onClose, onDone, onError }: { source: FlowSource; onClose: () => void; onDone: (model: string) => void; onError?: (text: string) => void }) {
  const [plan, setPlan] = useState<FlowPlan | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [face, setFace] = useState<'' | 'hugging' | 'civitai'>('');
  const [asked, setAsked] = useState(source);
  const look = useCallback(() => {
    let current = true;
    setError('');
    setPlan(null);
    api.workflowPlan(asked).then((p) => { if (current) setPlan(p); }, (e) => { if (current) setError(api.errorText(e)); });
    return () => { current = false; };
  }, [asked]);
  useEffect(() => look(), [look]);
  const start = async () => {
    if (!plan) return;
    setBusy(true);
    going.add(plan.name);
    const work = api.workflowSetUp(asked).finally(() => going.delete(plan.name));
    // A download goes on without this window; without one it is a moment.
    if (plan.missing > 0) { onClose(); work.then(onDone, (e) => { const text = api.errorText(e); if (text !== 'Stopped.') onError?.(text); }); return; }
    await work.then((model) => { onDone(model); onClose(); }, (e) => setError(api.errorText(e)));
    setBusy(false);
  };
  const closed = !!plan?.problem && /signed in on Hugging Face|does not accept your key/.test(plan.problem);
  const civitai = /with a Civitai key or a sign-in/.test(error);
  const lacking = plan?.files.filter((f) => !f.here) ?? [];
  if (face) return <Modal title={`Some files need your ${face === 'civitai' ? 'Civitai' : 'Hugging Face'} account`} onClose={() => setFace('')}>
    {face === 'civitai' ? <CivitaiCard onSaved={() => { setFace(''); look(); }} /> : <HuggingFaceCard onSaved={() => { setFace(''); look(); }} />}</Modal>;
  const put = plan?.in_comfy ? 'put it in ComfyUI' : 'set it up';
  return (
    <Modal wide title={plan ? `Set up ${plan.name}` : 'Looking at what it needs'} onClose={onClose}>
      <div className="flex min-h-40 flex-col gap-3">
        {!plan && !error && <p role="status" className="m-auto text-muted">ComfyUI is asked what this workflow needs. If it rests, it is started first: about 20 seconds.</p>}
        {error && <Note tone="bad" side={civitai ? <Button onClick={() => setFace('civitai')}>Connect to Civitai</Button> : <Button onClick={look}>Look again</Button>}>{error}</Note>}
        {plan && <>
          {plan.choices.length > 1 && asked.from === 'market' && <label className="flex items-center gap-3"><span className="shrink-0">There are {plan.choices.length} in this archive</span>
            <Select value={plan.inside} onChange={(e) => setAsked({ ...asked, inside: e.target.value })}>{plan.choices.map((c) => <option key={c} value={c}>{c}</option>)}</Select></label>}
          {(plan.page || plan.license) && <p className="text-[13px] text-muted">{plan.page && <Link url={plan.page}>Its page</Link>}{plan.page && plan.license && ' · '}{plan.license && `Licence of the workflow: ${plan.license}`}</p>}
          {plan.problem && <Note tone="warn" side={closed ? <Button onClick={() => setFace('hugging')}>Sign in</Button> : undefined}>{plan.problem}</Note>}
          {plan.paid && <Note tone="warn">It runs on somebody’s servers, for money from your account at comfy.org. You pay there, the Hub does not.</Note>}
          {plan.in_comfy && !plan.problem && <Note>{plan.in_comfy} It is put in the window of your ComfyUI instead, under Workflows, Omni AI Hub.</Note>}
          {plan.nodes.length > 0 && <section aria-label="Its add-ons">
            <p className="text-[13px]"><b>Add-ons it needs.</b> <span className="text-muted">They are programs of other people, so the Hub does not install them. Look at each one, then press Manager, Install missing custom nodes in ComfyUI.</span></p>
            <ul className="mt-1 max-h-48 divide-y divide-line overflow-x-hidden overflow-y-auto">{packs(plan.nodes).map((n) => <li key={n.pack || n.node} className="py-2">
              <span className="flex gap-3"><span className="min-w-0 flex-1 truncate" title={n.all.join(', ')}><b>{n.pack || n.node}</b>{n.pack && <span className="ml-2 text-[13px] text-muted">{n.all.join(', ')}</span>}</span>
                <span className="flex shrink-0 gap-3 text-[13px]"><span className="text-muted">{n.license || 'licence not known'}</span>{n.page && <Link url={n.page}>Page</Link>}{n.repo && n.repo !== n.page && <Link url={n.repo}>Code</Link>}</span></span>
              {(n.warning || !n.page) && <span className="block text-[13px] text-warn">! {n.warning || 'Nobody is known to have it.'}</span>}</li>)}</ul></section>}
          {(plan.files.length > 0 || plan.unknown.length > 0) && <ul aria-label="Its files" className="max-h-72 divide-y divide-line overflow-x-hidden overflow-y-auto">{plan.files.map((f) => (
            <li key={`${f.folder}/${f.name}`} className="flex items-center gap-3 py-2"><span className="min-w-0 flex-1"><span className="block truncate" title={f.name}>{f.name}</span><span className="block truncate text-[12px] text-muted">{f.folder} · <Link url={f.page}>{f.page.replace('https://huggingface.co/', '')}</Link></span></span>
              {f.here ? <span className="text-[13px] text-good">✓ You have it</span> : <span className="text-[13px] tabular-nums text-muted">{f.size ? size(f.size) : '–'}</span>}</li>))}
            {plan.unknown.map((name) => <li key={name} className="flex gap-3 py-2"><span className="min-w-0 flex-1 truncate" title={name}>{name}</span><span className="text-[13px] text-warn">! Not told where it is</span></li>)}</ul>}
          {plan.pictures > 0 && !plan.problem && <p className="text-[13px] text-muted">It works on {plan.pictures === 1 ? 'a picture' : `${plan.pictures} pictures`} you give it.</p>}
          {!plan.problem && plan.missing > 0 && <p className={cx('text-[13px]', TONES[FITS[plan.fit][1]])}>{FITS[plan.fit][0]}{plan.fit === 'fits' ? ' on your graphics card' : ''}. Every file is checked when it is here. Its makers’ licences are on the pages above.</p>}
        </>}
      </div>
      <div className="mt-4 flex justify-end gap-2"><Button onClick={onClose}>{plan?.problem ? 'Close' : 'Cancel'}</Button>
        {!plan?.problem && <Button look="main" busy={busy} disabled={!plan || plan.fit === 'too_big' && plan.missing > 0} onClick={() => void start()}>{lacking.length ? `Download ${size(plan!.missing)} and ${put}` : `${put[0]!.toUpperCase()}${put.slice(1)}`}</Button>}</div>
    </Modal>
  );
}

/** The nodes of one add-on together. */
function packs(nodes: FlowPlan['nodes']): (FlowPlan['nodes'][number] & { all: string[] })[] {
  const found = new Map<string, FlowPlan['nodes'][number] & { all: string[] }>();
  for (const n of nodes) {
    const had = found.get(n.pack || n.node);
    if (had) had.all.push(n.node); else found.set(n.pack || n.node, { ...n, all: [n.node] });
  }
  return [...found.values()];
}

/** Its picture, and its video while the pointer is on it. Only what is in sight is asked for. */
function Thumb({ flow }: { flow: MarketFlow }) {
  const [lost, setLost] = useState(false);
  const film = useRef<HTMLVideoElement>(null);
  const [over, setOver] = useState(false);
  const look = 'h-full w-full object-cover';
  useEffect(() => { if (over) void film.current?.play().catch(() => {}); }, [over]);
  return (
    <div className="relative grid aspect-[4/3] w-full place-items-center overflow-hidden bg-raised text-muted" onMouseEnter={() => setOver(true)} onMouseLeave={() => setOver(false)}>
      {flow.picture && !lost ? <img src={flow.picture} alt="" loading="lazy" decoding="async" referrerPolicy="no-referrer" className={look} onError={() => setLost(true)} /> : <Film size={26} strokeWidth={1.4} aria-hidden />}
      {flow.film && over && <video ref={film} src={flow.film} muted loop playsInline className={cx(look, 'absolute inset-0')} />}
      {flow.film && !over && <span className="absolute right-2 bottom-2 grid size-6 place-items-center rounded-full bg-black/60 text-white" title="Hold the pointer here to see its video"><Play size={12} fill="currentColor" aria-hidden /></span>}
    </div>
  );
}

function Card({ flow, job, folder, onSetUp }: { flow: MarketFlow; job?: Job; folder: boolean; onSetUp: () => void }) {
  const { go } = useHub();
  const part = job ? partOf(job) : null;
  const button = 'w-full !py-1.5 text-[13px]';
  const [name, tone] = RUNS[flow.runs];
  const video = KINDS.videos.some(([id]) => flow.kinds.includes(id));
  const forms = FORMS.filter(([id]) => flow.forms.includes(id));
  return (
    <li className="relative flex flex-col overflow-hidden rounded-2xl border border-line bg-panel transition-colors hover:border-muted">
      <Thumb flow={flow} />
      <div className="flex flex-1 flex-col gap-1.5 p-3">
        <b className="truncate text-[15px]" title={flow.name}>{flow.name}</b>
        <p className="truncate text-[12px] text-muted" title={flow.license && `Licence: ${flow.license}`}>{flow.by || SOURCES.find(([id]) => id === flow.source.split('/')[0])?.[1]} · <Link url={flow.page}>page</Link></p>
        <p className="line-clamp-2 min-h-10 text-[13px] leading-5 text-muted" title={flow.about}>{flow.about}</p>
        <p className="flex flex-wrap gap-1 text-[12px]">{flow.kinds.slice(0, 2).map((k) => <span key={k} className="rounded bg-raised px-1.5 py-0.5 text-muted">{EVERY.find(([id]) => id === k)?.[1] ?? k}</span>)}
          {forms.map(([id, n]) => <span key={id} className="rounded bg-accent-soft px-1.5 py-0.5 text-accent">{n}</span>)}</p>
        <p className="mt-auto flex justify-between gap-2 text-[12px]"><span className={tone} title={flow.why}>{name}</span>
          <span className={flow.missing === 0 ? 'text-good' : 'text-muted'}>{flow.missing === 0 ? 'All files are here' : flow.missing ? `about ${size(flow.missing)}` : flow.size ? size(flow.size) : ''}</span></p>
        {flow.lacks.length > 0 && <p className="truncate text-[12px] text-warn" title={flow.lacks.join(', ')}>! Needs {flow.lacks.length === 1 ? 'an add-on' : `${flow.lacks.length} add-ons`}: {flow.lacks.join(', ')}</p>}
      </div>
      <div className="relative border-t border-line p-2">
        {job && <span className="absolute -top-px left-0 h-0.5 bg-accent" style={{ width: `${part ?? 0}%` }} aria-hidden />}
        {flow.have ? <Button className={cx(button, '!text-good')} title="It is a model now. Open the Playground" onClick={() => go('play', video ? 'video' : 'images')}><Check size={14} aria-hidden />Ready<Play size={12} aria-hidden /></Button>
          : job ? <Button className={button} title="Stop the download" onClick={() => void api.comfyCancel(job.key.slice('comfy/'.length))}><Square size={11} fill="currentColor" aria-hidden />{part === null || job.waiting ? 'Waits its turn' : `${Math.round(part)}%`}</Button>
          : <Button className={button} busy={going.has(flow.model)} disabled={!folder} aria-label={`Look at what ${flow.name} needs`} onClick={onSetUp}>{!going.has(flow.model) && (flow.runs === 'cloud' ? <Cloud size={14} aria-hidden /> : <Download size={14} aria-hidden />)}Look and set up</Button>}
      </div>
    </li>
  );
}

/** Where they come from, and why some are not shown. */
function Counts({ market, hidden, shown, onClose }: { market: Market; hidden: Record<string, number>; shown: MarketFlow[]; onClose: () => void }) {
  const of = (id: string) => market.entries.filter((e) => e.source === id).length;
  const why = (list: Record<string, number>) => Object.entries(list).map(([text, n]) => `${text}: ${n}`).join(' · ');
  return (
    <Modal wide title="Where the workflows come from" onClose={onClose}>
      <DataTable id="flow-sources" label="Sources" rows={market.sources} keyOf={(s) => s.id} columns={[
        { id: 'name', title: 'Source', by: (s) => s.name, cell: (s) => <Link url={s.page}>{s.name}</Link> },
        { id: 'found', title: 'Found', right: true, biggest: true, className: 'w-24', by: (s) => s.found, cell: (s) => `${s.found}${s.more ? '+' : ''}` },
        { id: 'list', title: 'In the list', right: true, biggest: true, className: 'w-28', by: (s) => of(s.id), cell: (s) => of(s.id) },
        { id: 'shown', title: 'Shown now', right: true, biggest: true, className: 'w-28', by: (s) => shown.filter((e) => e.source === s.id).length, cell: (s) => shown.filter((e) => e.source === s.id).length },
        { id: 'out', title: 'Left out of the list, and why', className: 'w-2/5', cell: (s) => <span className="text-[13px] text-muted">{s.problem && <span className="block text-warn">! {s.problem}</span>}{why(s.left_out) || (s.problem ? '' : 'None')}</span> },
      ]} />
      <p className="mt-4 text-[13px] text-muted"><b>Hidden now by your filters:</b> {why(hidden) || 'none'}.</p>
      {market.sources.some((s) => s.more) && <p className="mt-1 text-[13px] text-muted">+ means that the site has more than the Hub reads at once. Type your words and press “Look in Civitai too” to find the others.</p>}
      <div className="mt-4 flex justify-end"><Button onClick={onClose}>Close</Button></div>
    </Modal>
  );
}

const NOTHING = { kinds: [] as string[], runs: [] as string[], forms: [] as string[], sources: [] as string[] };
/** The page as it was left. */
const left: { market: Market | null; found: MarketFlow[]; group: 'all' | keyof typeof KINDS; words: string; wish: typeof NOTHING; open: (keyof typeof NOTHING)[] } = { market: null, found: [], group: 'all', words: '', wish: NOTHING, open: [] };
let reading: Promise<Market> | null = null;
/** One reading at a time, also when the page is left and opened again. */
const readAgain = () => (reading ??= api.marketView(true).finally(() => { reading = null; }));

/** Workflows of ComfyUI from all their places: choose one, see what it needs, press once. Only words and previews are read until then. */
export function GetWorkflows({ folder, onDone }: { folder: boolean; onDone: () => void }) {
  const [market, setMarket] = useState(left.market);
  const [found, setFound] = useState(left.found);
  const [group, setGroup] = useState(left.group);
  const [words, setWords] = useState(left.words);
  const [wish, setWish] = useState(left.wish);
  const [open, setOpen] = useState(left.open);
  const [busy, setBusy] = useState<'' | 'read' | 'civitai'>('');
  const [counts, setCounts] = useState(false);
  const [chosen, setChosen] = useState<MarketFlow | null>(null);
  const [said, setSaid] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const jobs = (useDownloads() ?? []).filter((d) => d.state === 'now');
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  useEffect(() => { Object.assign(left, { market, found, group, words, wish, open }); }, [market, found, group, words, wish, open]);
  const failed = (e: unknown) => { if (alive.current) setSaid({ tone: 'bad', text: api.errorText(e) }); };
  const look = useCallback(() => api.marketView(false).then((m) => { if (alive.current) setMarket(m); return m; }), []);
  const refresh = useCallback(() => { setBusy('read'); return readAgain().then((m) => { left.market = m; if (alive.current) setMarket(m); }, failed).finally(() => { if (alive.current) setBusy(''); }); }, []);
  useEffect(() => {
    if (!left.market) setBusy('read');
    // Older than a day: shown at once, and read again meanwhile.
    void look().then((m) => (m.at && Date.now() / 1000 - m.at > DAY ? refresh() : setBusy('')), (e) => { failed(e); setBusy(''); });
  }, [look, refresh]);

  const known = new Set(market?.entries.map((e) => e.id));
  const all = [...(market?.entries ?? []), ...found.filter((f) => !known.has(f.id))];
  const inGroup = group === 'all' ? EVERY : KINDS[group];
  const here = group === 'all' ? all : all.filter((f) => inGroup.some(([id]) => f.kinds.includes(id)));
  const { shown, hidden } = flowsFor(here, { ...wish, words });
  const { part, pager } = useParts(shown, 24, `${group}|${words}|${JSON.stringify(wish)}`);
  // How many there would be with the other filters as they are. The words are looked for only once.
  const worded = flowsFor(here, { ...NOTHING, runs: Object.keys(RUNS), words }).shown;
  const many = (change: Partial<typeof NOTHING>) => flowsFor(worded, { ...wish, words: '', ...change }).shown.length;
  const rows: [string, keyof typeof NOTHING, [string, string, string?][]][] = [
    ['What', 'kinds', inGroup], ['Where', 'runs', (Object.keys(RUNS) as Runs[]).map((id) => [id, RUNS[id][0], RUNS[id][2]])], ['Model', 'forms', FORMS], ['From', 'sources', SOURCES],
  ];
  const inCivitai = () => {
    setBusy('civitai');
    void api.marketFind(words.trim()).then((list) => { if (!alive.current) return; setFound((old) => [...old.filter((o) => !list.some((n) => n.id === o.id)), ...list]); if (!list.length) setSaid({ tone: 'good', text: 'Civitai has none with these words.' }); }, failed).finally(() => { if (alive.current) setBusy(''); });
  };
  const filtered = !!words || Object.values(wish).some((w) => w.length);
  return (
    <div className="flex flex-col gap-4">
      {said && <Toast tone={said.tone} onClose={() => setSaid(null)}>{said.text}</Toast>}
      <p className="max-w-[110ch] text-muted">Workflows from ComfyUI, from its community, from GitHub and from Civitai. Choose one to see what it needs; nothing is downloaded before you press Download.</p>
      <div className="flex flex-wrap items-center gap-2">
        <Tabs label="What it makes" value={group} onChange={(g) => { setGroup(g); setWish({ ...wish, kinds: [] }); }} tabs={[['all', 'All'], ['videos', 'Videos'], ['pictures', 'Pictures'], ['rest', 'Sound and 3D']]} />
        <Input aria-label="Search workflows" placeholder="Search: upscale, anime, Qwen, Wan…" className="!w-auto min-w-40 flex-1" value={words} onChange={(e) => setWords(e.target.value)} />
        <Button disabled={!words.trim() || !!busy} busy={busy === 'civitai'} title="Civitai has thousands. This asks it for those with your words." onClick={inCivitai}>Look in Civitai too</Button>
        <Button busy={busy === 'read'} disabled={!!busy} title="Reads the names and previews from all sources again" onClick={() => void refresh()}>{busy !== 'read' && <RefreshCw size={14} aria-hidden />}Refresh catalog</Button>
      </div>
      {market && <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-[13px] text-muted">
        {market.entries.length > 0 && <div role="group" aria-label="Filters" className="flex flex-wrap gap-2">{rows.map(([label, key, options]) => {
          const on = open.includes(key);
          const chosen = options.filter(([id]) => wish[key].includes(id)).map(([, name]) => name);
          return <button key={key} type="button" aria-expanded={on} onClick={() => setOpen(on ? open.filter((k) => k !== key) : [...open, key])}
            className={`flex h-8 cursor-pointer items-center gap-1.5 rounded-lg border px-3 hover:text-ink ${chosen.length ? 'border-accent text-ink' : 'border-line'}`}>
            <span>{label}{chosen.length > 0 && `: ${chosen[0]}${chosen.length > 1 ? ` +${chosen.length - 1}` : ''}`}</span>
            <ChevronDown size={14} aria-hidden className={on ? 'rotate-180' : ''} /></button>;
        })}</div>}
        <span><b className="text-ink">{market.sources.reduce((n, s) => n + s.found, 0).toLocaleString('en-US')} found</b>, {shown.length.toLocaleString('en-US')} shown{market.at > 0 && `, read ${new Date(market.at * 1000).toLocaleString('en-US', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' })}`}.</span>
        <Button look="quiet" className="!px-0 !py-0 text-[13px]" onClick={() => setCounts(true)}>Where from, and what is left out?</Button>
        {filtered && <Button look="quiet" className="!px-0 !py-0 text-[13px]" onClick={() => { setWish(NOTHING); setWords(''); }}>Clear the filters</Button>}</div>}
      {market && market.entries.length > 0 && rows.some(([, key]) => open.includes(key)) && <div className="flex flex-col gap-2">{rows.filter(([, key]) => open.includes(key)).map(([label, key, options]) => (
        <div key={key} className="flex items-baseline gap-3"><span className="w-14 shrink-0 text-[13px] text-muted">{label}</span>
          <Filters label={label} value={wish[key]} onChange={(next) => setWish({ ...wish, [key]: next })}
            options={options.map(([id, name, title]) => ({ id, name, title, count: many({ [key]: [id] }) })).filter((o) => o.count > 0 || wish[key].includes(o.id))} /></div>
      ))}</div>}
      {market?.sources.some((s) => s.problem) && <Note tone="warn" side={<Button onClick={() => setCounts(true)}>Which?</Button>}>Some sources did not answer. What was read from them before is still here.</Note>}
      {!folder && <Note>Choose your ComfyUI under Setup first: the files go in its own folder.</Note>}
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-4">{part.map((f) => <Card key={f.id} flow={f} folder={folder} job={jobs.find((j) => j.key === `comfy/workflow-${f.model}`)} onSetUp={() => setChosen(f)} />)}</ul>
      {!market ? <p role="status" className="py-6 text-center text-muted">{busy ? 'Reading the catalogue from its sources. The first time takes up to half a minute.' : 'The catalogue could not be read. Press Refresh catalog.'}</p>
        : !shown.length && <p className="py-6 text-center text-muted">Nothing like this. Try other words, press fewer filters, or look in Civitai too.</p>}
      {pager}
      {counts && market && <Counts market={market} hidden={hidden} shown={shown} onClose={() => setCounts(false)} />}
      {chosen && <SetUp key={chosen.id} source={{ from: 'market', id: chosen.id }} onClose={() => setChosen(null)} onError={failed}
        onDone={(model) => {
          if (alive.current) setSaid({ tone: 'good', text: model ? `${chosen.name} is ready. Choose it in the Playground, under Model.` : `${chosen.name} is in your ComfyUI now, under Workflows, Omni AI Hub.` });
          void look().catch(() => {});
          onDone();
        }} />}
    </div>
  );
}
