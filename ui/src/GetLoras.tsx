import { Check, Download, Eye, EyeOff, ImageOff, Settings, Square } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { CivitaiCard } from './Civitai.tsx';
import { HuggingFaceCard } from './HuggingFace.tsx';
import { AdultsAsk } from './Loras.tsx';
import { gigabytes } from './live.ts';
import { partOf } from './downloads.ts';
import type { ButtonHTMLAttributes } from 'react';
import type { FoundLora, LorasView } from './types.ts';
import { keepPlace, PER_PAGE, placeOf, read, START } from './pages.ts';
import type { Place } from './pages.ts';
import { useDownloads } from './working.ts';
import { Button, cx, IconButton, Input, Link, Modal, Note, Pager, Popover, Select, Tabs as Switch, Toast, Toggle } from './ui.tsx';

const size = (bytes: number) => (bytes >= 1e9 ? gigabytes(bytes) : `${Math.max(1, Math.round(bytes / 1e6))} MB`);
const KINDS = ['style', 'character', 'concept', 'clothing', 'poses', 'background', 'buildings', 'vehicle', 'objects', 'animal', 'action', 'photography', 'anime'];
/** Not saved on purpose: after a restart the pictures for adults are blurred again. */
let blurred = true;
const many = (n: number) => (n >= 1000 ? `${Math.round(n / 1000)}k` : `${n}`);

function Chip({ on, className, ...rest }: ButtonHTMLAttributes<HTMLButtonElement> & { on: boolean }) {
  return <button type="button" aria-pressed={on} {...rest} className={cx('rounded-full border px-3 py-1 text-[13px] capitalize transition-colors disabled:opacity-40', on ? 'border-accent bg-accent-soft text-accent' : 'border-line text-muted enabled:hover:border-muted enabled:hover:text-ink', className)} />;
}

interface Asked { using: string; from: 'civitai' | 'huggingface'; base: string; words: string; tag: string; newest: boolean }
/** What was looked for the last time. Not that it was NSFW: SFW comes first each time. */
function lastAsked(): Partial<Asked> { try { return (JSON.parse(localStorage.getItem('lora-search') ?? '{}') ?? {}) as Partial<Asked>; } catch { return {}; } }

/** LoRAs to download for a model the user has. */
export default function GetLoras({ using, onMine }: { using: string; onMine: () => void }) {
  const [view, setView] = useState<LorasView | null>(null);
  const [last] = useState(lastAsked);
  const [from, setFrom] = useState<Asked['from']>(last.from === 'civitai' ? 'civitai' : 'huggingface');
  const [base, setBase] = useState('');
  const [typed, setTyped] = useState(last.words ?? '');
  const [words, setWords] = useState(last.words ?? '');
  const [newest, setNewest] = useState(last.newest === true);
  const [tag, setTag] = useState(last.tag ?? '');
  const [blur, setBlur] = useState(blurred);
  const [safe, setSafe] = useState(true);
  const [adult, setAdult] = useState(false);
  const [asking, setAsking] = useState(false);
  /** What the site gave last, for which question and cursor. */
  const [page, setPage] = useState<{ key: string; cursor: string; found: FoundLora[] } | null>(null);
  const [place, setPlace] = useState<Place>(START);
  const top = useRef<HTMLDivElement>(null);
  const [busy, setBusy] = useState(true);
  const [said, setSaid] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const [key, setKey] = useState(false);
  const [face, setFace] = useState(false);
  const [agree, setAgree] = useState('');
  const [ended, setEnded] = useState(false);
  useEffect(() => { void api.civitaiView().then((v) => setEnded(v.ended && !v.key_hint), () => {}); }, [key]);
  const asked = useRef(0);
  const look = useCallback(() => api.lorasView().then((v) => { setView(v); return v; }), []);
  useEffect(() => {
    void look().then((v) => setBase((last.using === using && last.base) || v.models.find(([id]) => using.endsWith(`/${id}`))?.[1] || v.models.find(([, b]) => b)?.[1] || 'sdxl'), (e) => setSaid({ tone: 'bad', text: api.errorText(e) }));
  }, [look, using, last]);
  const key_ = JSON.stringify([from, base, words, from === 'civitai' ? tag : '', newest, safe, adult]);
  const show = useCallback(async (to: Place) => {
    const turn = ++asked.current;
    const [cursor] = to.steps[to.at]!;
    setPlace(to);
    if (page?.key === key_ && page.cursor === cursor) { setBusy(false); keepPlace(key_, to); return; }
    setBusy(true);
    try {
      const got = await api.loraSearch({ from, base, words, tag: from === 'civitai' ? tag : '', newest, safe, adult, next: cursor });
      // An answer to an older question comes too late.
      if (turn !== asked.current) return;
      const now = read(to, got.found.length, got.next);
      setPage({ key: key_, cursor, found: got.found });
      setPlace(now);
      keepPlace(key_, now);
    } catch (e) {
      if (turn !== asked.current) return;
      setPage(null);
      setSaid({ tone: 'bad', text: api.errorText(e) });
    }
    setBusy(false);
  }, [key_, page, from, base, words, newest, tag, safe, adult]);
  const go = (at: number) => { void show({ ...place, at }); top.current?.scrollIntoView({ block: 'start' }); };
  // A new question goes on from the page it was left at.
  const begin = useRef(show);
  begin.current = show;
  useEffect(() => {
    if (!base) return;
    localStorage.setItem('lora-search', JSON.stringify({ using, from, base, words, tag, newest } satisfies Asked));
    void begin.current(placeOf(key_));
  }, [key_, using, from, base, words, tag, newest]);
  const part = place.steps[place.at]![1];
  const current = page?.key === key_;
  const cards = current && (busy || page.cursor === place.steps[place.at]![0]) ? page.found.slice(busy ? 0 : part * PER_PAGE, busy ? PER_PAGE : (part + 1) * PER_PAGE) : [];
  const mine = new Set(view?.models.map(([, b]) => b));
  const bases = view?.bases.filter(([id]) => id && id !== 'flux2') ?? [];
  const get = async (lora: FoundLora, id: string) => {
    try {
      await api.loraGet(lora.from, base, id);
      setSaid({ tone: 'good', text: `${lora.name} is here. Turn it on under LoRAs.` });
      await look();
    } catch (e) {
      const text = api.errorText(e);
      if (text.includes('signed in on Hugging Face') || text.startsWith('Hugging Face does not accept')) setFace(true);
      else if (text.includes('agree to something')) setAgree(lora.page);
      else if (text.includes('Civitai key') || text.includes('Sign in again')) setKey(true);
      else if (text !== 'Stopped.') setSaid({ tone: 'bad', text });
    }
  };
  return (
    <div ref={top} className="flex scroll-mt-4 flex-col gap-4">
      {said && <Toast tone={said.tone} onClose={() => setSaid(null)}>{said.text}</Toast>}
      {ended && from === 'civitai' && <Note tone="warn" side={<Button onClick={() => setKey(true)}>Sign in again</Button>}>Your sign-in to Civitai has ended. You can look around, but about half of the LoRAs need it.</Note>}
      <form className="flex flex-wrap gap-2" onSubmit={(e) => { e.preventDefault(); setWords(typed.trim()); }}>
        <Switch label="From where" value={from} onChange={setFrom} tabs={[['huggingface', 'Hugging Face'], ['civitai', 'Civitai']]} />
        <Select aria-label="For which model" className="!w-52" value={base} onChange={(e) => setBase(e.target.value)}>
          <optgroup label="Models you have">{bases.filter(([id]) => mine.has(id)).map(([id, n]) => <option key={id} value={id}>{n}</option>)}</optgroup>
          <optgroup label="Others">{bases.filter(([id]) => !mine.has(id)).map(([id, n]) => <option key={id} value={id}>{n}</option>)}</optgroup>
        </Select>
        <Input aria-label="Search LoRAs" placeholder="Search: watercolor, pixel art, camera…" className="!w-auto min-w-44 flex-1" value={typed} onChange={(e) => { setTyped(e.target.value); if (!e.target.value) setWords(''); }} />
        <Select aria-label="Order" className="!w-44" value={newest ? 'new' : 'most'} onChange={(e) => setNewest(e.target.value === 'new')}><option value="most">Most downloaded</option><option value="new">Newest</option></Select>
        <Popover className="!bottom-auto !left-auto right-0 top-full mt-2 w-80" button={(open, flip) => <IconButton icon={Settings} name="Settings of this page" on={open} aria-expanded={open} onClick={flip} />}>
          <div className="flex items-center gap-3 px-3 py-2">
            <span className="flex-1">Blur NSFW pictures<span className="block text-[13px] text-muted">On again each time the Hub starts.</span></span>
            <Toggle label="Blur NSFW pictures" on={blur} onChange={(on) => { blurred = on; setBlur(on); }} />
          </div>
        </Popover>
      </form>
      <div className="flex flex-wrap items-center gap-1.5">
        <Chip on={safe} className="!normal-case" title="For everybody" onClick={() => { if (adult) setSafe(!safe); }}>SFW</Chip>
        <Chip on={adult} className="!normal-case" title="Only for adults, 18+" onClick={() => { if (adult) { setAdult(false); setSafe(true); } else if (view?.adults) setAdult(true); else setAsking(true); }}>NSFW</Chip>
        <span className="mx-1.5 h-5 w-px bg-line" aria-hidden />
        {['', ...KINDS, ...(tag && !KINDS.includes(tag) ? [tag] : [])].map((t) => <Chip key={t} on={from === 'civitai' && tag === t} disabled={from !== 'civitai'} title={from === 'civitai' ? undefined : 'Only Civitai sorts them like this'} onClick={() => setTag(t)}>{t || 'All'}</Chip>)}
      </div>
      <ul className={cx('grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4', busy && 'opacity-40')}>
        {cards.map((l) => <Found key={l.page} lora={l} have={new Set(view?.loras.map((x) => x.id))} onGet={(id) => get(l, id)} onTag={(t) => { setTag(t); setTyped(''); setWords(''); }} blur={blur} onMine={onMine} folder={!!view?.folder} />)}
      </ul>
      {busy && <p className="py-6 text-center text-muted">Looking in {from === 'civitai' ? 'Civitai' : 'Hugging Face'}…</p>}
      {!busy && current && !cards.length && <p className="py-6 text-center text-muted">{place.at || place.steps.length > 1 ? 'Nothing for you on this page. Look at the next one.' : 'Nothing found. Try other words, or the other place.'}</p>}
      {!busy && !page && <Button className="self-center" onClick={() => void show(START)}>Look again from the first page</Button>}
      <Pager at={place.at} total={place.steps.length} busy={busy} more={place.steps.length > 1 && place.steps.at(-1)![1] === 0 && place.at < place.steps.length - 1} onGo={go} className="py-2" />
      {asking && <AdultsAsk account={!!view?.account} onClose={() => setAsking(false)} onOn={async () => { await look(); setAdult(true); }} />}
      {face && <Modal title="This one needs your Hugging Face account" onClose={() => setFace(false)}><HuggingFaceCard onSaved={() => { setFace(false); setSaid({ tone: 'good', text: 'Good. Press Download again.' }); }} /></Modal>}
      {agree && <Modal title="Its maker asks for your agreement" onClose={() => setAgree('')}><p className="mb-4 text-muted">Open the page of the model on Hugging Face, read the terms and agree there. Some makers answer at once, others look at each request. Then press Download again.</p><Link url={agree}>Open its page</Link></Modal>}
      {key && <Modal title="This one needs your Civitai account" onClose={() => setKey(false)}><CivitaiCard onSaved={() => { setKey(false); setSaid({ tone: 'good', text: 'Good. Press Download again.' }); }} /></Modal>}
    </div>
  );
}

/** The first picture; a press shows all, bigger. Those for adults are blurred until the eye is pressed. */
function Pictures({ lora, blur, onOpen }: { blur: boolean; lora: FoundLora; onOpen: () => void }) {
  const [veiled, setVeiled] = useState(lora.adult && blur);
  useEffect(() => setVeiled(lora.adult && blur), [lora.adult, blur]);
  return (
    <span className="relative block aspect-square w-full overflow-hidden bg-raised">
      <button type="button" aria-label={veiled ? `Show the picture of ${lora.name} (18+)` : `More about ${lora.name}`} onClick={() => (veiled ? setVeiled(false) : onOpen())} className="block h-full w-full">
        <img src={lora.pictures[0]} alt="" loading="lazy" className={cx('h-full w-full object-cover object-[50%_25%]', veiled && 'scale-125 blur-xl')} />
        {veiled && <span className="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/40 text-[12px] font-semibold text-white"><Eye size={26} aria-hidden />Show</span>}
      </button>
      {lora.adult && blur && !veiled && <button type="button" aria-label="Hide the picture" onClick={() => setVeiled(true)} className="absolute right-2 top-2 rounded-md bg-black/60 p-1.5 text-white"><EyeOff size={15} aria-hidden /></button>}
    </span>
  );
}

/** Everything its page says that matters before it is used. */
function About({ lora, blur, onTag, onClose }: { blur: boolean; lora: FoundLora; onTag: (tag: string) => void; onClose: () => void }) {
  const [at, setAt] = useState(0);
  // Opened from the name, its pictures were not asked for yet.
  const [veiled, setVeiled] = useState(lora.adult && blur);
  const big = lora.pictures[at];
  return (
    <Modal title={lora.name} onClose={onClose}>
      {big && <button type="button" disabled={!veiled} aria-label={veiled ? 'Show the pictures (18+)' : 'The picture'} onClick={() => setVeiled(false)} className="relative block h-[44vh] w-full overflow-hidden rounded-lg bg-raised">
        <img src={big.replace('/width=450/', '/width=1024/')} alt="" className={cx('h-full w-full object-contain', veiled && 'blur-2xl')} />
        {veiled && <span className="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/40 font-semibold text-white"><Eye size={28} aria-hidden />Show</span>}
      </button>}
      {lora.pictures.length > 1 && !veiled && <div className="mt-2 flex justify-center gap-2">{lora.pictures.map((p, n) => (
        <button key={p} type="button" aria-label={`Picture ${n + 1}`} aria-pressed={n === at} onClick={() => setAt(n)} className={cx('size-12 overflow-hidden rounded-md border-2', n === at ? 'border-accent' : 'border-transparent')}><img src={p} alt="" className="h-full w-full object-cover" /></button>))}</div>}
      <div className="mt-4 flex flex-col gap-3 text-[13px] select-text">
        {lora.about && <p className="break-words text-muted">{lora.about}{lora.about.length >= 300 && '…'}</p>}
        {lora.words && <p><b>Words it listens to: </b>{lora.words}<span className="block text-muted">The Hub adds them to your prompt while it is on.</span></p>}
        <div><b>What its maker allows</b><ul className="mt-1 list-disc pl-5 text-muted">{(lora.terms.length ? lora.terms : [`Licence: ${lora.license}.`]).map((t) => <li key={t}>{t}</li>)}</ul></div>
        {lora.tags.length > 0 && <div className="flex flex-wrap gap-1.5">{lora.tags.map((t) => <Chip key={t} on={false} onClick={() => { onTag(t); onClose(); }}>{t}</Chip>)}</div>}
        <Link url={lora.page}>Its page</Link>
      </div>
    </Modal>
  );
}

function Found({ lora, have, onGet, onMine, onTag, folder, blur }: { blur: boolean; onTag: (tag: string) => void; lora: FoundLora; have: Set<string>; onGet: (id: string) => Promise<void>; onMine: () => void; folder: boolean }) {
  const [id, setId] = useState(lora.files[0]![0]);
  const [asking, setAsking] = useState(false);
  const [open, setOpen] = useState(false);
  const file = lora.files.find((f) => f[0] === id) ?? lora.files[0]!;
  const job = (useDownloads() ?? []).find((d) => d.state === 'now' && d.key === `comfy/lora-${file[3]}`);
  const part = job ? partOf(job) : null;
  const here = have.has(file[3]);
  const about = lora.about || (lora.words ? `Say “${lora.words}” in the prompt to use it.` : 'Its maker wrote no description.');
  const small = 'shrink-0 !w-[104px] !px-2 !py-1 text-[13px]';
  return (
    <li className="flex flex-col overflow-hidden rounded-2xl border border-line bg-panel transition-colors hover:border-muted">
      <div className="relative">
        {lora.pictures.length ? <Pictures lora={lora} blur={blur} onOpen={() => setOpen(true)} />
          : <span className={cx('flex items-center justify-center bg-raised text-muted', lora.from === 'huggingface' ? 'h-16' : 'aspect-square')}><ImageOff size={22} strokeWidth={1.5} aria-label="No picture" /></span>}
        {lora.adult && <span className="pointer-events-none absolute left-2 top-2 rounded-md bg-black/70 px-1.5 py-0.5 text-[12px] font-semibold text-white">18+</span>}
      </div>
      <div className="flex flex-1 flex-col gap-1.5 p-3">
        <button type="button" className="truncate text-left text-[15px] font-bold hover:text-accent" title={lora.name} onClick={() => setOpen(true)}>{lora.name}</button>
        <p className="line-clamp-3 min-h-[60px] text-[13px] leading-5 break-words text-muted" title={about}>{about}</p>
        <p className="mt-auto truncate text-[12px] text-muted" title={`${lora.by}. ${lora.license}.`}>{[file[2] > 0 && size(file[2]), `${many(lora.downloads)} downloads`, lora.by].filter(Boolean).join(' · ')}</p>
        <p className="flex justify-between gap-2 text-[12px]"><span className="truncate text-muted" title={lora.license}>{lora.gated ? 'Needs your account' : lora.license}</span><span className="shrink-0"><Link url={lora.page}>Its page</Link></span></p>
      </div>
      <div className="relative flex h-12 items-center justify-between gap-2 border-t border-line px-3">
        {job && <span className="absolute -top-px left-0 h-0.5 bg-accent" style={{ width: `${part ?? 0}%` }} aria-hidden />}
        {lora.files.length > 1 ? <Select aria-label={`Which one of ${lora.name}`} className="min-w-0 flex-1 !py-1 text-[13px]" value={id} onChange={(e) => setId(e.target.value)}>{lora.files.map((f) => <option key={f[0]} value={f[0]}>{f[1]}</option>)}</Select>
          : <span className="min-w-0 truncate text-[13px] text-muted" title={file[1]}>{file[1]}</span>}
        {here ? <Button look="quiet" className={cx(small, '!text-good')} title="You have it. Press to turn it on under LoRAs" onClick={onMine}><Check size={14} aria-hidden />Installed</Button>
          : job ? <Button className={small} title="Stop the download" onClick={() => void api.comfyCancel(job.key.slice('comfy/'.length))}><Square size={11} fill="currentColor" aria-hidden />{part === null ? 'Waiting' : `${Math.round(part)}%`}</Button>
          : <Button className={small} busy={asking} disabled={!folder} aria-label={`Download ${lora.name}`} onClick={() => { setAsking(true); void onGet(id).finally(() => setAsking(false)); }}>{!asking && <Download size={14} aria-hidden />}Download</Button>}
      </div>
      {open && <About lora={lora} blur={blur} onTag={onTag} onClose={() => setOpen(false)} />}
    </li>
  );
}
