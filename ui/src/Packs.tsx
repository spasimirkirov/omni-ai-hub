import { Check, Clapperboard, Eye } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import * as api from './api.ts';
import { CivitaiCard } from './Civitai.tsx';
import { Pictures } from './GetLoras.tsx';
import { gigabytes } from './live.ts';
import { FITS } from './logic.ts';
import { AdultsAsk } from './Loras.tsx';
import type { ComfyView, FoundLora, LorasView } from './types.ts';
import { Button, cx, Link, Modal, Note, Toast } from './ui.tsx';

interface Kit { id: string; name: string; about: string; /** Its model: a set of Get models. */ set: string; base: string; ask: { words?: string; tag?: string }[]; adult?: boolean }
/** Only what to look for: what is in a pack comes from Civitai at the moment of asking. */
const KITS: Kit[] = [
  { id: 'camera', name: 'Camera moves', about: 'The camera flies, turns, tilts or comes closer. Starts from a picture.', set: 'wan2.2-14b-i2v', base: 'wan-14b', ask: [{ words: 'camera' }, { words: 'drone' }] },
  { id: 'effects', name: 'Effects', about: 'Things freeze, burst or turn into others. Starts from a picture.', set: 'wan2.2-14b-i2v', base: 'wan-14b', ask: [{ words: 'effect' }, { words: 'transformation' }] },
  { id: 'action', name: 'Movement and action', about: 'What people and things do in the video. Starts from a picture.', set: 'wan2.2-14b-i2v', base: 'wan-14b', ask: [{ tag: 'action' }] },
  { id: 'styles', name: 'Styles, from words', about: 'Films, anime and other looks, without a picture to begin with.', set: 'wan2.2-14b-t2v', base: 'wan-14b-t2v', ask: [{ tag: 'style' }] },
  { id: 'sliders', name: 'Sliders, from words', about: 'More or less light, detail and so on, as strong as you set them.', set: 'wan2.2-14b-t2v', base: 'wan-14b-t2v', ask: [{ words: 'slider' }] },
  { id: 'middle', name: 'For a middle card', about: 'Effects and styles for Wan 5B, from words or from a picture.', set: 'wan2.2-5b', base: 'wan-5b', ask: [{ tag: 'style' }, { tag: 'action' }, { tag: 'concept' }] },
  { id: 'small', name: 'For a small card', about: 'Styles for the smallest Wan, from words.', set: 'wan2.1-1.3b', base: 'wan-1.3b', ask: [{ tag: 'style' }] },
  { id: 'nsfw', name: 'NSFW, from words', about: 'For adults. The most downloaded ones for Wan 14B.', set: 'wan2.2-14b-t2v', base: 'wan-14b-t2v', ask: [{}], adult: true },
  { id: 'nsfw-middle', name: 'NSFW, for a middle card', about: 'For adults. For Wan 5B, only with videos from words.', set: 'wan2.2-5b', base: 'wan-5b', ask: [{}], adult: true },
];
const SHOWN = 12;
const TICKED = 5;
/** Packs that are being downloaded, whatever page is open. */
const going = new Set<string>();

function Inside({ kit, set, view, onClose, onGet }: { kit: Kit; set?: ComfyView['sets'][number]; view: LorasView; onClose: () => void; onGet: (loras: FoundLora[]) => void }) {
  const [found, setFound] = useState<FoundLora[] | null>(null);
  const [error, setError] = useState('');
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  const have = new Set(view.loras.map((l) => l.id));
  const look = useCallback(() => {
    setError('');
    setFound(null);
    void Promise.all(kit.ask.map((a) => api.loraSearch({ from: 'civitai', base: kit.base, words: a.words ?? '', tag: a.tag ?? '', newest: false, safe: !kit.adult, adult: !!kit.adult, next: '' }))).then((pages) => {
      const all = new Map(pages.flatMap((p) => p.found).map((l) => [l.page, l]));
      const best = [...all.values()].sort((a, b) => b.downloads - a.downloads).slice(0, SHOWN);
      setFound(best);
      setTicked(new Set(best.slice(0, TICKED).map((l) => l.page)));
    }, (e) => setError(api.errorText(e)));
  }, [kit]);
  useEffect(look, [look]);
  const isHere = (l: FoundLora) => have.has(l.files[0]![3]);
  const chosen = (found ?? []).filter((l) => ticked.has(l.page) && !isHere(l));
  const size = chosen.reduce((sum, l) => sum + l.files[0]![2], set?.missing ?? 0);
  return (
    <Modal wide title={kit.name} onClose={onClose}>
      <div className="flex min-h-60 flex-col gap-3">
        <p className="text-muted">{set?.missing ? <>The model <b className="text-ink">{set.name}</b> comes with it, {gigabytes(set.missing)}. </> : <>You have the model. </>}Choose the LoRAs you want.</p>
        {error && <Note tone="bad" side={<Button onClick={look}>Look again</Button>}>{error}</Note>}
        {!found && !error && <p role="status" className="m-auto text-muted">Looking in Civitai…</p>}
        {found && !found.length && <p className="m-auto text-muted">Civitai has none for this now.</p>}
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3">{found?.map((l) => {
          const on = ticked.has(l.page);
          const flip = () => { const next = new Set(ticked); if (on) next.delete(l.page); else next.add(l.page); setTicked(next); };
          return (
            <li key={l.page} className={cx('flex gap-3 rounded-xl border p-2', on && !isHere(l) ? 'border-accent' : 'border-line')}>
              <span className="w-24 shrink-0 self-start overflow-hidden rounded-lg">{l.pictures.length ? <Pictures lora={l} blur onOpen={flip} /> : <span className="grid aspect-square place-items-center bg-raised text-muted"><Clapperboard size={22} aria-hidden /></span>}</span>
              <label className="flex min-w-0 flex-1 cursor-pointer flex-col gap-1 text-[13px]">
                <span className="flex items-start gap-2"><input type="checkbox" className="mt-1 accent-[var(--color-accent)]" checked={on || isHere(l)} disabled={isHere(l)} onChange={flip} /><b className="line-clamp-2 text-[14px]">{l.name}</b></span>
                <span className="line-clamp-2 text-muted">{l.about || l.words || 'Its maker wrote no description.'}</span>
                <span className="mt-auto flex justify-between gap-2 text-[12px] text-muted"><span>{isHere(l) ? <span className="text-good">✓ You have it</span> : gigabytes(l.files[0]![2])}</span><Link url={l.page}>Its page</Link></span>
              </label>
            </li>);
        })}</ul>
        {kit.adult && <p className="text-[13px] text-muted">Used for videos from words only, never with a picture you give. They stay off until you turn them on under LoRAs.</p>}
      </div>
      <div className="sticky -bottom-5 mt-4 flex justify-end gap-2 bg-panel py-3"><Button onClick={onClose}>Cancel</Button>
        <Button look="main" disabled={!found || !chosen.length && !set?.missing || set?.fit === 'too_big'} onClick={() => { onGet(chosen); onClose(); }}>{size ? `Download ${gigabytes(size)}` : 'Download'}{chosen.length > 0 && ` · ${chosen.length} LoRA${chosen.length === 1 ? '' : 's'}`}</Button></div>
    </Modal>
  );
}

/** A video model together with LoRAs that go with it. */
export function Packs({ sets, folder, onDone }: { sets: ComfyView['sets']; folder: boolean; onDone: () => void }) {
  const [view, setView] = useState<LorasView | null>(null);
  const [open, setOpen] = useState<Kit | null>(null);
  const [asking, setAsking] = useState<Kit | null>(null);
  const [account, setAccount] = useState(false);
  const [said, setSaid] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const [, redraw] = useState(0);
  const look = useCallback(() => api.lorasView().then((v) => { setView(v); return v; }), []);
  useEffect(() => { look().catch((e) => setSaid({ tone: 'bad', text: api.errorText(e) })); }, [look]);
  const get = async (kit: Kit, loras: FoundLora[]) => {
    going.add(kit.id);
    redraw((n) => n + 1);
    const failed: string[] = [];
    let why = '';
    try {
      // The small ones first: their addresses are good only for a short time.
      for (const l of loras) {
        try { await api.loraGet(l.from, kit.base, l.files[0]![0]); } catch (e) {
          why = api.errorText(e);
          if (why === 'Stopped.') return;
          failed.push(l.name);
          if (/Civitai key|Sign in again/.test(why)) { setAccount(true); return; }
        }
      }
      if (sets.find((s) => s.id === kit.set)?.missing) await api.comfyGet(kit.set);
      setSaid(failed.length ? { tone: 'bad', text: `Not downloaded: ${failed.join(', ')}. ${why}` } : { tone: 'good', text: `${kit.name} is ready. Choose the model in the Playground, under Video.` });
    } catch (e) { const text = api.errorText(e); if (text !== 'Stopped.') setSaid({ tone: 'bad', text }); } finally { going.delete(kit.id); redraw((n) => n + 1); await look().catch(() => {}); onDone(); }
  };
  return (
    <div className="flex flex-col gap-4">
      {said && <Toast tone={said.tone} onClose={() => setSaid(null)}>{said.text}</Toast>}
      <p className="max-w-[100ch] text-muted">A model for videos together with LoRAs that go with it. Look inside, take away what you do not want, and press once. What you have already is not downloaded again.</p>
      {!folder && <Note>Choose your ComfyUI under Setup first: the files go in its own folder.</Note>}
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-4">{KITS.map((kit) => {
        const set = sets.find((s) => s.id === kit.set);
        const [fit, tone] = FITS[set?.fit ?? 'fits'];
        return (
          <li key={kit.id} className="flex flex-col gap-2 rounded-2xl border border-line bg-panel p-4">
            <b className="flex items-center gap-2 text-[15px]"><Clapperboard size={16} aria-hidden />{kit.name}{kit.adult && <span className="ml-auto rounded-md bg-raised px-1.5 text-[12px]">18+</span>}</b>
            <p className="min-h-10 text-[13px] leading-5 text-muted">{kit.about}</p>
            <p className="flex justify-between gap-2 text-[12px]"><span className="truncate text-muted" title={set?.name}>{set?.name}</span>
              {set?.missing ? <span className={cx('shrink-0', { good: 'text-good', warn: 'text-warn', bad: 'text-bad' }[tone])}>{fit} · {gigabytes(set.missing)}</span> : <span className="flex shrink-0 items-center gap-1 text-good"><Check size={12} aria-hidden />You have the model</span>}</p>
            <Button className="mt-auto" busy={going.has(kit.id)} disabled={!folder || !view || going.has(kit.id)} onClick={() => (kit.adult && !view?.adults ? setAsking(kit) : setOpen(kit))}><Eye size={14} aria-hidden />{going.has(kit.id) ? 'Downloading' : 'Look inside'}</Button>
          </li>);
      })}</ul>
      {open && view && <Inside kit={open} set={sets.find((s) => s.id === open.set)} view={view} onClose={() => setOpen(null)} onGet={(loras) => void get(open, loras)} />}
      {asking && <AdultsAsk account={!!view?.account} onClose={() => setAsking(null)} onOn={async () => { await look(); setOpen(asking); }} />}
      {account && <Modal title="Some of these need your Civitai account" onClose={() => setAccount(false)}><CivitaiCard onSaved={() => { setAccount(false); setSaid({ tone: 'good', text: 'Good. Open the pack and press Download again: it goes on from where it stopped.' }); }} /></Modal>}
    </div>
  );
}
