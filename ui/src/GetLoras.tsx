import { Eye, EyeOff } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { CivitaiCard } from './Civitai.tsx';
import { gigabytes } from './live.ts';
import { partOf } from './downloads.ts';
import type { FoundLora, LorasView } from './types.ts';
import { useDownloads } from './working.ts';
import { Button, cx, Input, Link, Modal, Note, Select, Tabs as Switch, Toast } from './ui.tsx';

const size = (bytes: number) => (bytes >= 1e9 ? gigabytes(bytes) : `${Math.max(1, Math.round(bytes / 1e6))} MB`);
const many = (n: number) => (n >= 1000 ? `${Math.round(n / 1000)}k` : `${n}`);

/** LoRAs to download for a model the user has. */
export default function GetLoras({ using, onMine }: { using: string; onMine: () => void }) {
  const [view, setView] = useState<LorasView | null>(null);
  const [from, setFrom] = useState<'civitai' | 'huggingface'>('civitai');
  const [base, setBase] = useState('');
  const [typed, setTyped] = useState('');
  const [words, setWords] = useState('');
  const [newest, setNewest] = useState(false);
  const [page, setPage] = useState<{ found: FoundLora[]; next: string } | null>(null);
  const [busy, setBusy] = useState(true);
  const [said, setSaid] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const [key, setKey] = useState(false);
  const [ended, setEnded] = useState(false);
  useEffect(() => { void api.civitaiView().then((v) => setEnded(v.ended && !v.key_hint), () => {}); }, [key]);
  const asked = useRef(0);
  const look = useCallback(() => api.lorasView().then((v) => { setView(v); return v; }), []);
  useEffect(() => {
    void look().then((v) => setBase(v.models.find(([id]) => using.endsWith(`/${id}`))?.[1] || v.models.find(([, b]) => b)?.[1] || 'sdxl'), (e) => setSaid({ tone: 'bad', text: api.errorText(e) }));
  }, [look, using]);
  const search = useCallback(async (next: string) => {
    const turn = ++asked.current;
    setBusy(true);
    if (!next) setPage(null);
    try {
      const got = await api.loraSearch(from, base, words, newest, next);
      // An answer to an older question comes too late.
      if (turn === asked.current) setPage((old) => ({ found: [...(next ? old?.found ?? [] : []), ...got.found], next: got.next }));
    } catch (e) { if (turn === asked.current) setSaid({ tone: 'bad', text: api.errorText(e) }); }
    if (turn === asked.current) setBusy(false);
  }, [from, base, words, newest]);
  useEffect(() => { if (base) void search(''); }, [search, base]);
  const mine = new Set(view?.models.map(([, b]) => b));
  const bases = view?.bases.filter(([id]) => id && id !== 'flux2') ?? [];
  const get = async (lora: FoundLora, id: string) => {
    try {
      await api.loraGet(lora.from, base, id);
      setSaid({ tone: 'good', text: `${lora.name} is here. Turn it on under LoRAs.` });
      await look();
    } catch (e) {
      const text = api.errorText(e);
      if (text.includes('Civitai key') || text.includes('Sign in again')) setKey(true);
      else if (text !== 'Stopped.') setSaid({ tone: 'bad', text });
    }
  };
  return (
    <div className="flex flex-col gap-4">
      {said && <Toast tone={said.tone} onClose={() => setSaid(null)}>{said.text}</Toast>}
      {ended && from === 'civitai' && <Note tone="warn" side={<Button onClick={() => setKey(true)}>Sign in again</Button>}>Your sign-in to Civitai has ended. You can look around, but about half of the LoRAs need it.</Note>}
      <form className="flex flex-wrap gap-2" onSubmit={(e) => { e.preventDefault(); setWords(typed.trim()); }}>
        <Switch label="From where" value={from} onChange={setFrom} tabs={[['civitai', 'Civitai'], ['huggingface', 'Hugging Face']]} />
        <Select aria-label="For which model" className="!w-60" value={base} onChange={(e) => setBase(e.target.value)}>
          <optgroup label="Models you have">{bases.filter(([id]) => mine.has(id)).map(([id, n]) => <option key={id} value={id}>{n}</option>)}</optgroup>
          <optgroup label="Others">{bases.filter(([id]) => !mine.has(id)).map(([id, n]) => <option key={id} value={id}>{n}</option>)}</optgroup>
        </Select>
        <Input aria-label="Search LoRAs" placeholder="Search: watercolor, pixel art, camera…" className="!w-auto min-w-56 flex-1" value={typed} onChange={(e) => { setTyped(e.target.value); if (!e.target.value) setWords(''); }} />
        <Select aria-label="Order" className="!w-44" value={newest ? 'new' : 'most'} onChange={(e) => setNewest(e.target.value === 'new')}><option value="most">Most downloaded</option><option value="new">Newest</option></Select>
      </form>
      <p className="-mt-1 text-[13px] text-muted">Only those for the chosen kind of model are shown. {view?.adults ? 'Those for adults (18+) are shown too; press the eye to see a picture.' : 'Those for adults are not shown.'} Read the page of a LoRA before you use its pictures for business.</p>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(340px,1fr))] gap-3">
        {page?.found.map((l) => <Found key={l.page} lora={l} have={new Set(view?.loras.map((x) => x.id))} onGet={(id) => get(l, id)} onMine={onMine} folder={!!view?.folder} />)}
      </ul>
      {busy && <p className="py-6 text-center text-muted">Looking in {from === 'civitai' ? 'Civitai' : 'Hugging Face'}…</p>}
      {!busy && page && !page.found.length && <p className="py-6 text-center text-muted">Nothing found. Try other words, or the other place.</p>}
      {!busy && page?.next && <Button className="self-center" onClick={() => void search(page.next)}>Show more</Button>}
      {key && <Modal title="This one needs your Civitai account" onClose={() => setKey(false)}><CivitaiCard onSaved={() => { setKey(false); setSaid({ tone: 'good', text: 'Good. Press Download again.' }); }} /></Modal>}
    </div>
  );
}

/** The first picture; a press shows all, bigger. Those for adults are blurred until the eye is pressed. */
function Pictures({ lora }: { lora: FoundLora }) {
  const [veiled, setVeiled] = useState(lora.adult);
  const [at, setAt] = useState<number | null>(null);
  return (
    <span className="relative h-32 w-24 shrink-0 overflow-hidden rounded-lg bg-raised">
      <button type="button" aria-label={veiled ? `Show the picture of ${lora.name} (18+)` : `Bigger pictures of ${lora.name}`} onClick={() => (veiled ? setVeiled(false) : setAt(0))} className="block h-full w-full">
        <img src={lora.pictures[0]} alt="" loading="lazy" className={cx('h-full w-full object-cover', veiled && 'scale-125 blur-xl')} />
        {veiled && <span className="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/40 text-[12px] font-semibold text-white"><Eye size={22} aria-hidden />18+</span>}
      </button>
      {lora.adult && !veiled && <button type="button" aria-label="Hide the picture" onClick={() => setVeiled(true)} className="absolute right-1 top-1 rounded-md bg-black/60 p-1 text-white"><EyeOff size={14} aria-hidden /></button>}
      {at !== null && <Modal title={lora.name} onClose={() => setAt(null)}>
        <img src={lora.pictures[at]!.replace('/width=320/', '/width=1024/')} alt="" className="mx-auto h-[60vh] max-w-full rounded-lg object-contain" />
        {lora.pictures.length > 1 && <div className="mt-3 flex justify-center gap-2">{lora.pictures.map((p, n) => (
          <button key={p} type="button" aria-label={`Picture ${n + 1}`} aria-pressed={n === at} onClick={() => setAt(n)} className={cx('h-14 w-11 overflow-hidden rounded-md border-2', n === at ? 'border-accent' : 'border-transparent')}><img src={p} alt="" className="h-full w-full object-cover" /></button>))}</div>}
      </Modal>}
    </span>
  );
}

function Found({ lora, have, onGet, onMine, folder }: { lora: FoundLora; have: Set<string>; onGet: (id: string) => Promise<void>; onMine: () => void; folder: boolean }) {
  const [id, setId] = useState(lora.files[0]![0]);
  const [asking, setAsking] = useState(false);
  const file = lora.files.find((f) => f[0] === id) ?? lora.files[0]!;
  const job = (useDownloads() ?? []).find((d) => d.state === 'now' && d.key === `comfy/lora-${file[3]}`);
  const part = job ? partOf(job) : null;
  return (
    <li className="flex gap-3 rounded-2xl border border-line bg-panel p-3">
      {lora.pictures.length ? <Pictures lora={lora} /> : <span className="flex h-32 w-24 shrink-0 items-center justify-center rounded-lg bg-raised text-[12px] text-muted">{lora.adult ? '18+' : 'No picture'}</span>}
      <div className="flex min-w-0 flex-1 flex-col">
        <b className="truncate" title={lora.name}>{lora.name}</b>
        <span className="truncate text-[13px] text-muted">{lora.by} · {many(lora.downloads)} downloads{lora.adult && <span className="ml-1 text-warn">18+</span>}</span>
        <span className="truncate text-[13px] text-muted">{lora.license} · <Link url={lora.page}>Its page</Link></span>
        {lora.files.length > 1 ? <Select aria-label={`Which one of ${lora.name}`} className="mt-1 !py-1 text-[13px]" value={id} onChange={(e) => setId(e.target.value)}>{lora.files.map((f) => <option key={f[0]} value={f[0]}>{f[1]}</option>)}</Select> : <span className="mt-1 h-8" />}
        <span className="mt-auto">{have.has(file[3]) ? <Button look="quiet" className="!px-0" onClick={onMine}>✓ You have it. Turn it on</Button>
          : job ? <Button className="w-full" onClick={() => void api.comfyCancel(job.key.slice('comfy/'.length))}>Stop{part !== null && `, ${Math.round(part)}%`}</Button>
          : <Button className="w-full" busy={asking} disabled={!folder} onClick={() => { setAsking(true); void onGet(id).finally(() => setAsking(false)); }}>Download{file[2] > 0 && `, ${size(file[2])}`}</Button>}</span>
      </div>
    </li>
  );
}
