import { Check, Download, Image as Picture, Play, Square, Video } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { HuggingFaceCard } from './HuggingFace.tsx';
import { gigabytes } from './live.ts';
import { FITS } from './logic.ts';
import { partOf } from './downloads.ts';
import { useHub } from './state.tsx';
import type { Download as Job, FlowPlan, FlowSource, ReadyFlow } from './types.ts';
import { Button, cx, Input, Link, Modal, Note, Tabs, Toast, Toggle, useParts } from './ui.tsx';
import { useDownloads } from './working.ts';

const size = (bytes: number) => (bytes >= 1e9 ? gigabytes(bytes) : `${Math.max(1, Math.round(bytes / 1e6))} MB`);
/** What a workflow does, in the words people know from ComfyUI. */
const TASKS: [string, string][] = [['text-to-image', 'Text to Image'], ['image-edit', 'Image Edit'], ['upscale', 'Upscale'], ['controlnet', 'ControlNet'], ['inpaint-outpaint', 'Inpaint + Outpaint'],
  ['text-to-video', 'Text to Video'], ['image-to-video', 'Image to Video'], ['first-last-frame', 'First + Last Frame']];
const TONES = { good: 'text-good', warn: 'text-warn', bad: 'text-bad' };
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

/** Shows all that a workflow needs, and gets it with one press. */
export default function SetUp({ source, onClose, onDone, onError }: { source: FlowSource; onClose: () => void; onDone: (model: string) => void; onError?: (text: string) => void }) {
  const [plan, setPlan] = useState<FlowPlan | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [face, setFace] = useState(false);
  const [asked] = useState(source);
  const look = useCallback(() => { setError(''); setPlan(null); api.workflowPlan(asked).then(setPlan, (e) => setError(api.errorText(e))); }, [asked]);
  useEffect(look, [look]);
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
  const lacking = plan?.files.filter((f) => !f.here) ?? [];
  if (face) return <Modal title="Some files need your Hugging Face account" onClose={() => setFace(false)}><HuggingFaceCard onSaved={() => { setFace(false); look(); }} /></Modal>;
  return (
    <Modal wide title={plan ? `Set up ${plan.name}` : 'Looking at what it needs'} onClose={onClose}>
      <div className="flex min-h-40 flex-col gap-3">
        {!plan && !error && <p role="status" className="m-auto text-muted">ComfyUI is asked what this workflow needs. If it rests, it is started first: about 20 seconds.</p>}
        {error && <Note tone="bad" side={<Button onClick={look}>Look again</Button>}>{error}</Note>}
        {plan && <>
          {plan.problem && <Note tone="warn" side={closed ? <Button onClick={() => setFace(true)}>Sign in</Button> : undefined}>{plan.problem}</Note>}
          {plan.nodes.length > 0 && <ul className="divide-y divide-line">{plan.nodes.map((n) => <li key={n.node} className="flex gap-3 py-2"><span className="min-w-0 flex-1 truncate">{n.node}</span>{n.page ? <Link url={n.page}>{n.pack}</Link> : <span className="text-muted">Nobody is known to have it</span>}</li>)}</ul>}
          {plan.files.length > 0 && <ul aria-label="Its files" className="max-h-72 divide-y divide-line overflow-y-auto">{plan.files.map((f) => (
            <li key={`${f.folder}/${f.name}`} className="flex items-center gap-3 py-2"><span className="min-w-0 flex-1"><span className="block truncate" title={f.name}>{f.name}</span><span className="block text-[12px] text-muted">{f.folder} · <Link url={f.page}>{f.page.replace('https://huggingface.co/', '')}</Link></span></span>
              {f.here ? <span className="text-[13px] text-good">✓ You have it</span> : <span className="text-[13px] tabular-nums text-muted">{f.size ? size(f.size) : '–'}</span>}</li>))}
            {plan.unknown.map((name) => <li key={name} className="flex gap-3 py-2"><span className="min-w-0 flex-1 truncate">{name}</span><span className="text-[13px] text-warn">! Not told where it is</span></li>)}</ul>}
          {plan.pictures > 0 && !plan.problem && <p className="text-[13px] text-muted">It works on {plan.pictures === 1 ? 'a picture' : `${plan.pictures} pictures`} you give it.</p>}
          {!plan.problem && plan.missing > 0 && <p className={cx('text-[13px]', TONES[FITS[plan.fit][1]])}>{FITS[plan.fit][0]}{plan.fit === 'fits' ? ' on your graphics card' : ''}. Every file is checked when it is here. Its makers’ licences are on the pages above.</p>}
        </>}
      </div>
      <div className="mt-4 flex justify-end gap-2"><Button onClick={onClose}>{plan?.problem ? 'Close' : 'Cancel'}</Button>
        {!plan?.problem && <Button look="main" busy={busy} disabled={!plan || plan.fit === 'too_big' && plan.missing > 0} onClick={() => void start()}>{lacking.length ? `Download ${size(plan!.missing)} and set it up` : 'Set it up'}</Button>}</div>
    </Modal>
  );
}

const seen = new Map<string, string>();
function Thumb({ flow }: { flow: ReadyFlow }) {
  const ref = useRef<HTMLDivElement>(null);
  const [src, setSrc] = useState(seen.get(flow.id) ?? '');
  useEffect(() => {
    setSrc(seen.get(flow.id) ?? '');
    if (seen.has(flow.id)) return;
    let current = true;
    void api.readyPicture(flow.id).then((b64) => { if (!b64) return; const url = `data:image/webp;base64,${b64}`; seen.set(flow.id, url); if (seen.size > 60) seen.delete(seen.keys().next().value!); if (current) setSrc(url); }, () => {});
    return () => { current = false; };
  }, [flow.id]);
  const Icon = flow.video ? Video : Picture;
  return <div ref={ref} className="grid aspect-[4/3] w-full place-items-center overflow-hidden bg-raised text-muted">{src ? <img src={src} alt="" className="h-full w-full object-cover" /> : <Icon size={26} strokeWidth={1.4} aria-hidden />}</div>;
}

function Card({ flow, job, folder, onSetUp }: { flow: ReadyFlow; job?: Job; folder: boolean; onSetUp: () => void }) {
  const { go } = useHub();
  const [fit, tone] = FITS[flow.fit];
  const part = job ? partOf(job) : null;
  const button = 'w-full !py-1.5 text-[13px]';
  return (
    <li className="relative flex flex-col overflow-hidden rounded-2xl border border-line bg-panel transition-colors hover:border-muted">
      <Thumb flow={flow} />
      <div className="flex flex-1 flex-col gap-1.5 p-3">
        <b className="truncate text-[15px]" title={flow.name}>{flow.name}</b>
        <p className="line-clamp-3 min-h-[60px] text-[13px] leading-5 text-muted" title={flow.about}>{flow.about}</p>
        <p className="mt-auto flex justify-between gap-2 text-[12px]"><span className="text-muted">{TASKS.find(([id]) => id === flow.task)?.[1]}{flow.pictures > 1 && ` · ${flow.pictures} pictures`}</span>
          <span className={flow.missing ? TONES[tone] : 'text-good'}>{flow.missing ? `${fit} · ${flow.missing < flow.size ? 'about ' : ''}${size(flow.missing)}` : 'All files are here'}</span></p>
      </div>
      <div className="relative border-t border-line p-2">
        {job && <span className="absolute -top-px left-0 h-0.5 bg-accent" style={{ width: `${part ?? 0}%` }} aria-hidden />}
        {flow.have ? <Button className={cx(button, '!text-good')} title="It is a model now. Open the Playground" onClick={() => go('play', flow.video ? 'video' : 'images')}><Check size={14} aria-hidden />Ready<Play size={12} aria-hidden /></Button>
          : job ? <Button className={button} title="Stop the download" onClick={() => void api.comfyCancel(job.key.slice('comfy/'.length))}><Square size={11} fill="currentColor" aria-hidden />{part === null || job.waiting ? 'Waits its turn' : `${Math.round(part)}%`}</Button>
          : <Button className={button} busy={going.has(flow.name)} disabled={!folder || flow.fit === 'too_big'} aria-label={`Set up ${flow.name}`} onClick={onSetUp}>{!going.has(flow.name) && <Download size={14} aria-hidden />}{flow.missing ? 'Set up' : 'Set up, nothing to download'}</Button>}
      </div>
    </li>
  );
}

/** Ready workflows of ComfyUI: choose one, press once, and it is a model of the Hub with all its files. */
export function GetWorkflows({ folder, onDone }: { folder: boolean; onDone: () => void }) {
  const [all, setAll] = useState<ReadyFlow[] | null>(null);
  const [kind, setKind] = useState('all');
  const [words, setWords] = useState('');
  const [fits, setFits] = useState(() => localStorage.getItem('flows-fit') !== 'no');
  const [chosen, setChosen] = useState<ReadyFlow | null>(null);
  const [said, setSaid] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const jobs = (useDownloads() ?? []).filter((d) => d.state === 'now');
  const look = useCallback(() => api.readyList().then(setAll, (e) => setSaid({ tone: 'bad', text: api.errorText(e) })), []);
  useEffect(() => { void look(); }, [look]);
  const asked = words.toLowerCase().split(/\s+/).filter(Boolean);
  const right = (all ?? []).filter((f) => (kind === 'all' || f.task === kind)
    && asked.every((w) => `${f.name} ${f.about} ${f.tags.join(' ')}`.toLowerCase().includes(w)));
  const list = right.filter((f) => !fits || f.fit === 'fits' || f.have || !f.missing);
  const slower = right.filter((f) => !list.includes(f) && f.fit === 'slower').length;
  const { part, pager } = useParts(list, 24, `${kind}|${words}|${fits}`);
  return (
    <div className="flex flex-col gap-4">
      {said && <Toast tone={said.tone} onClose={() => setSaid(null)}>{said.text}</Toast>}
      <p className="max-w-[100ch] text-muted">Choose what you want to do. The Hub gets every file the workflow needs, puts it where ComfyUI looks for it, and makes a model of the workflow for your programs and the Playground.</p>
      <Tabs label="What it does" value={kind} onChange={setKind} tabs={[['all', 'All'], ...TASKS.filter(([id]) => !all || all.some((f) => f.task === id))]} />
      <div className="flex flex-wrap items-center gap-2">
        <Input aria-label="Search workflows" placeholder="Search: upscale, anime, Qwen, Wan…" className="!w-auto min-w-44 flex-1" value={words} onChange={(e) => setWords(e.target.value)} />
        <span className="flex items-center gap-2 text-[13px]" title="Hides those your graphics card cannot hold whole">Only what fits<Toggle label="Only what fits" on={fits} onChange={(on) => { setFits(on); localStorage.setItem('flows-fit', on ? 'yes' : 'no'); }} /></span>
      </div>
      {!folder && <Note>Choose your ComfyUI under Setup first: the files go in its own folder.</Note>}
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-4">{part.map((f) => <Card key={f.id} flow={f} folder={folder} job={jobs.find((j) => j.key === `comfy/workflow-${f.name}`)} onSetUp={() => setChosen(f)} />)}</ul>
      {all === null ? <p className="py-6 text-center text-muted">Reading the workflows…</p>
        : !all.length ? <p className="py-6 text-center text-muted">This ComfyUI brings no workflows the Hub can read. Update ComfyUI and look again.</p>
        : !list.length && <p className="py-6 text-center text-muted">Nothing like this. Try other words{fits ? ', or turn off “Only what fits”' : ''}.</p>}
      {pager}
      {slower > 0 && <Note side={<Button onClick={() => { setFits(false); localStorage.setItem('flows-fit', 'no'); }}>Show them too</Button>}>{slower} more {slower === 1 ? 'is' : 'are'} bigger than your graphics card. They work, but slower: a part waits in the memory of the computer.</Note>}
      {chosen && <SetUp source={{ from: 'ready', id: chosen.id }} onClose={() => setChosen(null)} onError={(text) => { setSaid({ tone: 'bad', text }); void look(); }}
        onDone={() => { setSaid({ tone: 'good', text: `${chosen.name} is ready. Choose it in the Playground, under Model.` }); void look(); onDone(); }} />}
    </div>
  );
}
