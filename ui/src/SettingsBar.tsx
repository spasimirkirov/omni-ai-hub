import { ArrowLeftRight, ChevronDown, Dices, ImagePlus, Minus, PanelRightClose, Plus, Repeat, RotateCcw, SlidersHorizontal, Sparkles } from 'lucide-react';
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { ReactNode } from 'react';
import * as api from './api.ts';
import { dataUrl, readFile } from './files.ts';
import { choices, inUse, seconds } from './logic.ts';
import type { Choice } from './logic.ts';
import { useHub } from './state.tsx';
import type { With } from './agent.ts';
import type { Everything, Lora, LorasView, Range, Takes } from './types.ts';
import { cx, Input, Mark, ModelSelect, Slider, Toggle, Toast } from './ui.tsx';
import { addedText } from './addLoras.ts';
import { FILMS, fitting, NOTHING, planOf, planText, QUALITY, readWishes, SHAPES, stateOf, tooMuch, wanted, withPick } from './wishes.ts';
import type { Custom, Pick, Picked, Plan, Wishes } from './wishes.ts';

export type Making = 'images' | 'video';
const kept: Record<Making, Wishes> = { images: readWishes(localStorage.getItem('making-images')), video: readWishes(localStorage.getItem('making-video')) };
/** The seed of what was made last. */
const lastSeed: Record<Making, number | null> = { images: null, video: null };
const listeners = new Set<() => void>();
const heard = (l: () => void) => { listeners.add(l); return () => void listeners.delete(l); };
const tell = () => listeners.forEach((l) => l());
function put(kind: Making, wishes: Wishes) {
  kept[kind] = wishes;
  localStorage.setItem(`making-${kind}`, JSON.stringify(wishes));
  tell();
}
export const useWishes = (kind: Making): Wishes => useSyncExternalStore(heard, () => kept[kind]);
/** A model was chosen in the bar, in place of the one in use. */
export const choseModel = (kind: Making, uses: Everything['uses']) => kept[kind].model?.over === (inUse(uses, kind)[0] ?? '');
export function remember(kind: Making, seeds: number[]) { if (seeds.length) { lastSeed[kind] = seeds[0]!; tell(); } }

/** The models for it, the one that is used first. */
export function modelsFor(all: { uses: Everything['uses']; providers: Everything['providers']; aliases: Everything['aliases'] }, kind: Making): Choice[] {
  const first = inUse(all.uses, kind)[0] ?? '';
  const own = kept[kind].model;
  const chosen = own && own.over === first ? own.id : first;
  return choices(all.providers, all.aliases, kind).sort((a, b) => Number(b.id === chosen) - Number(a.id === chosen));
}

/** What the bar adds to a request. */
export async function asked(kind: Making, model: string, given: boolean, body: Record<string, unknown> & { loras?: Picked[] } = {}): Promise<Record<string, unknown>> {
  const [takes, view] = await Promise.all([api.modelOptions(model).catch(() => null), api.lorasView().catch(() => null)]);
  return takes ? wanted(takes, kept[kind], view?.loras ?? [], given, body) : {};
}

/** What the model takes, and the LoRAs there are. What was there before stays until the new is known, so that nothing jumps. */
export function useTakes(model: string, visible: boolean): { takes: Takes | null; view: LorasView | null; again: () => void } {
  const [turn, setTurn] = useState(0);
  const [now, setNow] = useState<{ takes: Takes | null; view: LorasView | null }>({ takes: null, view: null });
  useEffect(() => {
    if (!visible || !model) return;
    let current = true;
    void Promise.all([api.modelOptions(model).catch(() => null), api.lorasView().catch(() => null)]).then(([takes, view]) => { if (current) setNow({ takes, view }); });
    return () => { current = false; };
  }, [model, visible, turn]);
  return { ...now, again: () => setTurn((n) => n + 1) };
}

const Part = ({ title, side, children }: { title: ReactNode; side?: ReactNode; children?: ReactNode }) => (
  <section className="flex flex-col gap-2.5 border-t border-line px-4 py-3 first:border-t-0">
    <div className="flex min-h-5 items-center justify-between gap-2"><h3 className="text-[13px] font-semibold">{title}</h3>{side}</div>
    {children}
  </section>
);
const Small = ({ children, ...rest }: { children: ReactNode; title?: string; disabled?: boolean; onClick: () => void }) =>
  <button type="button" {...rest} className="inline-flex items-center gap-1 text-[12px] text-muted hover:text-ink disabled:invisible">{children}</button>;

function Slide({ name, range, value, step = 1, unit = '', onChange, about }: { name: string; range: Range; value: number | undefined; step?: number; unit?: string; about?: string; onChange: (value: number | undefined) => void }) {
  const now = value ?? range.usual;
  return (
    <div title={about}>
      <div className="flex h-5 items-center gap-2 text-[13px]"><span className="flex-1">{name}</span>
        <Small title={`Back to the usual ${range.usual}`} disabled={value === undefined || value === range.usual} onClick={() => onChange(undefined)}><RotateCcw size={12} aria-hidden />Usual</Small>
        <span className="min-w-8 text-right font-semibold tabular-nums">{now}{unit}</span></div>
      <Slider aria-label={name} min={range.min} max={range.max} step={step} value={now} className="w-full" onChange={onChange} />
    </div>
  );
}

function Count({ value, most, onChange }: { value: number; most: number; onChange: (value: number) => void }) {
  const step = (by: number, name: string, icon: ReactNode) => (
    <button type="button" aria-label={name} title={name} disabled={value + by < 1 || value + by > most} onClick={() => onChange(value + by)} className="grid size-8 place-items-center text-muted enabled:hover:bg-raised enabled:hover:text-ink disabled:opacity-35">{icon}</button>);
  return (
    <div role="group" aria-label="How many" className="flex items-center overflow-hidden rounded-lg border border-line bg-bg">
      {step(-1, 'One less', <Minus size={14} aria-hidden />)}<span aria-live="polite" className="w-7 text-center text-[13px] font-semibold tabular-nums">{value}</span>{step(1, 'One more', <Plus size={14} aria-hidden />)}
    </div>
  );
}

const BOX: Record<string, string> = { square: 'h-4 w-4', portrait: 'h-4.5 w-3.5', tall: 'h-5 w-3.5', very_tall: 'h-5 w-3', wide: 'h-3.5 w-5', very_wide: 'h-3 w-5.5' };
const press = (on: boolean) => cx('rounded-xl border transition-colors', on ? 'border-accent bg-accent-soft text-accent' : 'border-line bg-bg/40 text-muted hover:border-muted hover:text-ink');

/** How long the same thing took before on this computer. */
const TOOK = 'making-took';
const tookKey = (takes: Takes, plan: Plan, n: number) => [takes.model, planText(takes, plan), plan.quick ? 'quick' : '', n].join('|');
export function tookSo(takes: Takes, plan: Plan, n: number, ms: number) {
  const all = JSON.parse(localStorage.getItem(TOOK) ?? '{}') as Record<string, number>;
  const { [tookKey(takes, plan, n)]: _, ...rest } = all;
  localStorage.setItem(TOOK, JSON.stringify(Object.fromEntries([...Object.entries(rest).slice(-60), [tookKey(takes, plan, n), ms]])));
  tell();
}
const tookBefore = (takes: Takes, plan: Plan, n: number): number | undefined => { try { return (JSON.parse(localStorage.getItem(TOOK) ?? '{}') as Record<string, number>)[tookKey(takes, plan, n)]; } catch { return undefined; } };

/** What exactly will be made, and what speaks against it. */
function Result({ takes, plan, n, free }: { takes: Takes; plan: Plan; n: number; free: boolean }) {
  const took = tookBefore(takes, plan, n);
  const warning = tooMuch(takes, plan);
  if (free && !warning) return <p aria-live="polite" className="text-[12px] text-muted">As you ask for it in the chat.{took ? ` Took ${seconds(took)} the last time.` : ''}</p>;
  return (
    <div aria-live="polite" className="rounded-xl bg-raised px-3 py-2 text-[13px]">
      <p className="font-semibold tabular-nums">{free ? 'As you ask for it in the chat' : planText(takes, plan) || 'As the model likes it'}</p>
      <p className="min-h-5 text-[12px] text-muted">{took ? `Took ${seconds(took)} the last time` : 'The time is shown here once you have made one'}</p>
      {warning && <p className="mt-1 text-[12px] text-warn">! {warning}</p>}
    </div>
  );
}

function Shapes({ takes, wishes, set, given }: { takes: Takes; wishes: Wishes; set: (change: Partial<Wishes>) => void; given: boolean }) {
  const all = Object.values(takes.sizes);
  const shapes = given ? [] : SHAPES.filter(([id]) => all.some((sizes) => sizes[id]));
  const custom = takes.steps || takes.cfg || takes.seed;
  if (!shapes.length && !custom) return null;
  const few = !shapes.length;
  return (
    <div role="group" aria-label="Preset" className={cx('grid gap-1.5', few ? 'auto-cols-fr grid-flow-col' : 'grid-cols-4')}>
      {[['', 'Auto', ''], ...shapes, ...(custom ? [['custom', 'Custom', '']] : [])].map(([id, name, ratio]) => (
        <button key={id} type="button" aria-pressed={wishes.preset === id} onClick={() => set({ preset: id! })} className={cx(press(wishes.preset === id), 'flex items-center justify-center text-[12px]', few ? 'h-10 gap-2' : 'h-16 flex-col gap-0.5')}>
          <span className="grid h-6 place-items-center" aria-hidden>{BOX[id!] ? <span className={cx('block rounded-[3px] border-[1.5px] border-current', BOX[id!])} /> : id ? <SlidersHorizontal size={16} /> : <Sparkles size={16} />}</span>
          <span className="leading-tight">{name}</span>{ratio && <span className="text-[10px] leading-none opacity-70">{ratio}</span>}
        </button>))}
    </div>
  );
}

function Films({ takes, wishes, set, like }: { takes: Takes; wishes: Wishes; set: (change: Partial<Wishes>) => void; like: string }) {
  return (
    <div role="group" aria-label="Preset" className="grid grid-cols-2 gap-1.5">
      {[...FILMS, ['custom', 'Custom', 'Set everything yourself']].map(([id, name, about]) => (
        <button key={id} type="button" aria-pressed={wishes.preset === id} title={about} onClick={() => set({ preset: id! })} className={cx(press(wishes.preset === id), 'px-3 py-2 text-left', id === 'custom' && 'col-span-2')}>
          <span className="block text-[13px] font-semibold">{name}</span><span className="block truncate text-[11px] tabular-nums opacity-80">{id === 'custom' ? about : planText(takes, planOf(takes, { ...wishes, preset: id! }, like), true)}</span>
        </button>))}
    </div>
  );
}

/** A side in steps of 16, taken when one has finished writing it. */
function Side({ name, value, most, onChange }: { name: string; value: number; most: number; onChange: (value: number) => void }) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  const done = () => { const n = Math.min(most, Math.max(256, Math.round((Number(text) || value) / 16) * 16)); setText(String(n)); if (n !== value) onChange(n); };
  return <label className="min-w-0 flex-1 text-[12px] text-muted">{name}<Input inputMode="numeric" aria-label={name} className="mt-1 tabular-nums" value={text} onChange={(e) => setText(e.target.value.replaceAll(/\D/g, '').slice(0, 4))} onBlur={done} onKeyDown={(e) => { if (e.key === 'Enter') done(); }} /></label>;
}

/** Only what the model really takes. */
function Own({ takes, wishes, set, plan, by, given }: { takes: Takes; wishes: Wishes; set: (change: Partial<Wishes>) => void; plan: Plan; given: boolean; by: (which: 'steps' | 'cfg', value: number | undefined) => void }) {
  const film = takes.service === 'video';
  const [width = 0, height = 0] = (plan.size ?? '').split('x').map(Number);
  const own = (change: Custom) => set({ custom: { ...wishes.custom, ...change } });
  const most = film ? 1280 : 2048;
  return (
    <div className="flex flex-col gap-2.5">
      {width > 0 && (film || !given) && <div className="flex items-end gap-2"><Side name="Width" value={width} most={most} onChange={(w) => own({ width: w, height })} />
        <button type="button" title="Swap width and height" onClick={() => own({ width: height, height: width })} className="mb-0.5 rounded-lg p-2 text-muted hover:bg-raised hover:text-ink"><ArrowLeftRight size={15} aria-hidden /><span className="sr-only">Swap width and height</span></button>
        <Side name="Height" value={height} most={most} onChange={(h) => own({ width, height: h })} /></div>}
      {takes.seconds && <Slide name="Seconds" range={takes.seconds} value={wishes.custom.seconds} about="Longer takes much longer to make" onChange={(s) => own({ seconds: s })} />}
      {takes.fps && <Slide name="Pictures a second" range={takes.fps} value={wishes.custom.fps} about={`FPS. The model was taught at ${takes.fps.usual}: more plays the movement faster${takes.most_frames ? ` and gives a shorter video, as it makes at most ${takes.most_frames} pictures` : ' and takes longer'}.`} onChange={(fps) => own({ fps })} />}
      {takes.steps && <Slide name="Steps" range={takes.steps} value={wishes.steps[takes.model]} about="More steps take longer; past the usual they change little" onChange={(v) => by('steps', v)} />}
      {takes.cfg && <Slide name="CFG" step={0.5} range={takes.cfg} value={wishes.cfg[takes.model]} about="How closely it follows the prompt" onChange={(v) => by('cfg', v)} />}
    </div>
  );
}

const faces = new Map<string, string>();
/** Small, so that a picture of any size can be given. */
async function shrunk(file: File): Promise<string> {
  const picture = new Image();
  picture.src = await readFile(file);
  await picture.decode();
  const side = 320;
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = side;
  const by = side / Math.min(picture.naturalWidth, picture.naturalHeight);
  canvas.getContext('2d')!.drawImage(picture, (side - picture.naturalWidth * by) / 2, (side - picture.naturalHeight * by) / 2, picture.naturalWidth * by, picture.naturalHeight * by);
  return canvas.toDataURL('image/jpeg', 0.85);
}

/** Its small picture. A press gives it another. */
function Face({ lora, name }: { lora: Lora; name: string }) {
  const [src, setSrc] = useState(faces.get(lora.id) ?? '');
  const file = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!lora.picture || faces.has(lora.id)) return;
    let current = true;
    void api.loraPicture(lora.id).then((b64) => { if (b64) { faces.set(lora.id, dataUrl(b64)); if (current) setSrc(dataUrl(b64)); } }, () => {});
    return () => { current = false; };
  }, [lora.id, lora.picture]);
  const give = async (f?: File) => {
    if (!f) return;
    const url = await shrunk(f).catch(() => '');
    if (!url) return;
    await api.loraPictureSet(lora.id, url.slice(url.indexOf(',') + 1)).then(() => { faces.set(lora.id, url); setSrc(url); }, () => {});
  };
  const does = `Choose a picture for ${name}`;
  return (
    <button type="button" aria-label={does} title={does} onClick={() => file.current?.click()} className="group relative size-11 shrink-0 overflow-hidden rounded-lg bg-raised">
      {src ? <img src={src} alt="" className="h-full w-full object-cover" /> : <span className="grid h-full place-items-center"><Mark name={name} /></span>}
      <span className="absolute inset-0 grid place-items-center bg-black/45 text-white opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100"><ImagePlus size={18} aria-hidden /></span>
      <input ref={file} type="file" accept="image/png,image/jpeg,image/webp" hidden onChange={(e) => { void give(e.target.files?.[0]); e.target.value = ''; }} />
    </button>
  );
}

const short = (model: string) => model.slice(model.lastIndexOf('/') + 1);
/** "qwen-image-edit · LoRA: ink style" */
export const withText = ({ model, loras, ai }: With) => [`${short(model)}${ai.model ? ' (chosen by the AI)' : ''}`, loras.length && `${loras.length > 1 ? 'LoRAs' : 'LoRA'}: ${loras.map((id) => `${id.replaceAll(/[-_]+/g, ' ')}${ai.loras.includes(id) ? ' (chosen by the AI)' : ''}`).join(', ')}`].filter(Boolean).join(' · ');

const ByAi = () => <span title="The AI chose it for the last one. Turn it on to keep it" className="rounded bg-accent px-1 text-[10px] leading-4 font-bold text-on-accent">AI</span>;

/** As high on as off, so that a press moves nothing; its trigger words open below it. */
function LoraLine({ lora, wishes, given, ai, set }: { lora: Lora; wishes: Wishes; given: boolean; ai: boolean; set: (change: Pick) => void }) {
  const is = stateOf(lora, wishes);
  const name = lora.id.replaceAll(/[-_]+/g, ' ');
  const barred = given && lora.new_only;
  const on = is.on && !barred;
  const [words, setWords] = useState(false);
  return (
    <li className="flex flex-col gap-2 py-2" title={barred ? 'It is used for new ones only, never on a given picture.' : undefined}>
      <div className="flex items-center gap-2.5">
        <Face lora={lora} name={name} />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2"><span className={cx('min-w-0 flex-1 truncate text-[13px]', on ? 'font-semibold' : 'text-muted')} title={lora.id}>{name}</span>
            {ai && !on && <ByAi />}
            <Toggle label={`Use ${name}`} on={on} disabled={barred} onChange={(next) => set({ on: next })} /></div>
          <div className="mt-1 flex h-5 items-center gap-2 text-[12px] text-muted">
            {on ? <><Slider aria-label={`How strong ${name} is`} min={0.1} max={1.5} step={0.05} value={is.strength} className="min-w-0 flex-1" onChange={(strength) => set({ strength })} />
              <span className="w-9 text-right text-ink tabular-nums">{Math.round(is.strength * 100)}%</span></> : <span className="min-w-0 flex-1 truncate opacity-70">{barred ? 'Only for new pictures' : lora.triggers.join(', ') || 'Off'}</span>}
            {lora.triggers.length > 0 && <button type="button" aria-expanded={words} aria-label={`Trigger words of ${name}`} title="Trigger words" onClick={() => setWords(!words)} className="grid size-5 shrink-0 place-items-center rounded hover:bg-raised hover:text-ink"><ChevronDown size={14} aria-hidden className={cx('transition-transform', words && 'rotate-180')} /></button>}
          </div>
        </div>
      </div>
      {words && <div role="group" aria-label={`Trigger words of ${name}`} className={cx('flex flex-wrap gap-1', !on && 'opacity-40')}>
        {lora.triggers.map((word) => {
          const said = !is.off.includes(word);
          return <button key={word} type="button" disabled={!on} aria-pressed={said} title={said ? 'Goes into the prompt. Press to leave it out' : 'Left out. Press to put it in the prompt'} onClick={() => set({ off: said ? [...is.off, word] : is.off.filter((w) => w !== word) })}
            className={cx('max-w-full truncate rounded-full border px-2 py-0.5 text-[12px] transition-colors', said ? 'border-accent/60 bg-accent-soft text-accent' : 'border-line text-muted enabled:hover:text-ink')}>{word}</button>;
        })}
      </div>}
    </li>
  );
}

const FIRST = 5;
/** Those that are on come first when the list opens; after that none changes its place. */
function LoraList({ loras, wishes, given, ai, set }: { loras: Lora[]; wishes: Wishes; given: boolean; ai: string[]; set: (lora: Lora, change: Pick) => void }) {
  const [first] = useState(() => loras.filter((l) => stateOf(l, wishes).on).map((l) => l.id));
  const [whole, setWhole] = useState(false);
  const sorted = [...loras].sort((a, b) => Number(first.includes(b.id)) - Number(first.includes(a.id)));
  const shown = Math.max(FIRST, first.length);
  return (
    <>
      <ul aria-label="LoRAs for this model" className="-my-1 divide-y divide-line">{(whole ? sorted : sorted.slice(0, shown)).map((l) => <LoraLine key={l.id} lora={l} wishes={wishes} given={given} ai={ai.includes(l.id)} set={(change) => set(l, change)} />)}</ul>
      {loras.length > shown && <button type="button" aria-expanded={whole} onClick={() => setWhole(!whole)} className="h-8 rounded-lg border border-line text-[12px] text-muted hover:border-muted hover:text-ink">{whole ? 'Show fewer' : `Show all ${loras.length}`}</button>}
    </>
  );
}

/** What the next picture or video is made with: only what this model takes. It folds to a narrow strip. */
export default function SettingsBar({ kind, place, visible, given, like, free, top, better, chooses, used }: {
  /** What the last one was made with, where a chat model chooses. */ used?: With;
  kind: Making; /** It remembers for each place whether it is folded. */ place: string; visible: boolean; given: boolean;
  /** The size of what it starts from, or ''. */ like: string; /** What is not chosen is said in the chat. */ free?: boolean; top?: ReactNode;
  better: { on: boolean; set: (on: boolean) => void; writer: string; about?: string };
  /** The chat model chooses what fits; `what`: which things. */ chooses: { on: boolean; set: (on: boolean) => void; what: string; about: string };
}) {
  const { all, go } = useHub();
  const wishes = useWishes(kind);
  const last = useSyncExternalStore(heard, () => lastSeed[kind]);
  const [open, setOpen] = useState(() => (localStorage.getItem(`bar-${place}`) ?? (place === 'chat' && window.innerWidth < 1400 ? 'no' : 'yes')) === 'yes');
  const options = modelsFor(all, kind);
  const model = options[0]?.id ?? '';
  const { takes, view, again } = useTakes(model, visible && open);
  const [said, setSaid] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const addLora = (base: string) => void api.loraAdd(base).then((got) => { if (!got.length) return; again(); setSaid({ tone: 'good', text: addedText(got, base, view?.bases ?? []) }); }, (e) => setSaid({ tone: 'bad', text: api.errorText(e) }));
  const fold = (next: boolean) => { setOpen(next); localStorage.setItem(`bar-${place}`, next ? 'yes' : 'no'); };
  const set = (change: Partial<Wishes>) => put(kind, { ...wishes, ...change });
  const by = (which: 'steps' | 'cfg', value: number | undefined) => { const { [model]: _, ...rest } = wishes[which]; set({ [which]: value === undefined ? rest : { ...rest, [model]: value } }); };
  if (!open) return (
    <aside aria-label="Settings" className="border-l border-line bg-panel">
      <button type="button" aria-expanded={false} title="Settings of what you make" onClick={() => fold(true)} className="flex h-full w-11 flex-col items-center gap-3 pt-4 text-muted transition hover:bg-raised hover:text-ink"><SlidersHorizontal size={18} aria-hidden /><span className="text-[12px] [writing-mode:vertical-rl]">Settings</span></button>
    </aside>
  );
  const own = wishes.preset === 'custom';
  const plan = takes ? planOf(takes, wishes, like) : {};
  const cfg = takes?.cfg && ((own && wishes.cfg[model]) || takes.cfg.usual);
  const scales = Object.keys(takes?.sizes ?? {});
  const scale = scales.includes(wishes.scale) ? wishes.scale : 'normal';
  const loras = fitting(view?.loras ?? [], takes);
  const using = loras.filter((l) => stateOf(l, wishes).on && !(given && l.new_only)).length;
  const touched = JSON.stringify({ ...wishes, model: undefined }) !== JSON.stringify(NOTHING);
  return (
    <aside aria-label="Settings" className="flex w-[340px] min-h-0 flex-col border-l border-line bg-panel">
      <div className="flex h-12 shrink-0 items-center gap-1 border-b border-line pr-2 pl-4"><h2 className="flex-1 font-semibold">Settings</h2>
        <Small title="Everything as the model likes it; the model stays" disabled={!touched} onClick={() => put(kind, { ...NOTHING, ...(wishes.model && { model: wishes.model }) })}><RotateCcw size={12} aria-hidden />Reset</Small>
        <button type="button" aria-expanded title="Fold the settings" onClick={() => fold(false)} className="rounded-lg p-1.5 text-muted hover:bg-raised hover:text-ink"><PanelRightClose size={17} aria-hidden /><span className="sr-only">Fold the settings</span></button></div>
      {said && <Toast tone={said.tone} onClose={() => setSaid(null)}>{said.text}</Toast>}
      <div className="thin min-h-0 flex-1 overflow-y-auto [will-change:scroll-position]">
        {top && <div className="px-4 py-3">{top}</div>}
        <Part title="Model"><ModelSelect label="Model" value={model} options={options.map((o) => ({ ...o, label: o.label.replace(/^workflow\//, '') }))} onChange={(id) => set({ model: id && id !== inUse(all.uses, kind)[0] ? { id, over: inUse(all.uses, kind)[0] ?? '' } : undefined })} />
          <div className="flex items-center gap-2 text-[13px]" title={better.writer ? better.about ?? `${better.writer} corrects your words and writes them the way the model likes them.` : 'Choose a chat model first, under Models in use.'}>
            <span className="min-w-0 flex-1">Write my prompt better first<span className="block truncate text-[12px] text-muted">{better.writer ? `with ${better.writer.slice(better.writer.lastIndexOf('/') + 1)}` : 'needs a chat model'}</span></span>
            <Toggle label="Write my prompt better first" disabled={!better.writer} on={better.on && !!better.writer} onChange={better.set} />
          </div>
          <div className="flex items-center gap-2 text-[13px]" title={chooses.about}>
            <span className="min-w-0 flex-1">Let the AI choose<span className="block truncate text-[12px] text-muted">{better.writer ? chooses.what : 'needs a chat model'}</span></span>
            <Toggle label="Let the AI choose" disabled={!better.writer} on={chooses.on && !!better.writer} onChange={chooses.set} />
          </div>
          {chooses.on && free && <p className="line-clamp-2 h-[36px] text-[12px] leading-[18px] text-muted" title={used && withText(used)}>{used && (used.ai.model || used.ai.loras.length) ? <><ByAi /> {[used.ai.model && short(used.model), ...used.ai.loras.map((id) => id.replaceAll(/[-_]+/g, ' '))].filter(Boolean).join(' · ')}</> : 'What the AI chooses is shown here. Your own switches stay as they are.'}</p>}</Part>
        {takes && <>
          {(kind === 'video' ? !!takes.seconds : true) && <Part title={kind === 'video' ? 'What to make' : 'Format'}>
            {kind === 'video' ? <Films takes={takes} wishes={wishes} set={set} like={like} /> : <Shapes takes={takes} wishes={wishes} set={set} given={given} />}
            {own && <Own takes={takes} wishes={wishes} set={set} plan={plan} by={by} given={given} />}
            {kind === 'images' && !given && !own && scales.length > 1 && <div role="group" aria-label="Quality" className="flex rounded-xl bg-raised p-1">{QUALITY.filter(([id]) => scales.includes(id)).map(([id, name]) => <button key={id} type="button" aria-pressed={id === scale} onClick={() => set({ scale: id })} className={cx('h-8 flex-1 rounded-lg text-[13px] transition-colors', id === scale ? 'bg-panel font-semibold text-accent shadow' : 'text-muted hover:text-ink')}>{name}</button>)}</div>}
            {given && kind === 'images' ? <p className="text-[12px] text-muted">It keeps the size of the picture you change.</p> : <Result takes={takes} plan={plan} n={wishes.n} free={!!free && !wishes.preset} />}
          </Part>}
          {takes.n > 1 && <Part title="How many" side={<Count value={Math.min(wishes.n, takes.n, 10)} most={Math.min(10, takes.n)} onChange={(n) => set({ n })} />} />}
          {takes.loras && <Part title={<>LoRAs{using > 0 && <span className="ml-1.5 font-normal text-accent">{using} on</span>}</>} side={<span className="flex gap-3"><Small title="Those that are on under Providers, ComfyUI, LoRAs" disabled={!wishes.loras[takes.loras]} onClick={() => { const { [takes.loras!]: _, ...rest } = wishes.loras; set({ loras: rest }); }}><RotateCcw size={12} aria-hidden />Usual</Small><Small title="Look for new ones" onClick={() => go('providers', kind, 'comfyui')}>Get more</Small></span>}>
            {loras.length ? <LoraList key={takes.loras} loras={loras} wishes={wishes} given={given} ai={used?.ai.loras ?? []} set={(l, change) => put(kind, withPick(kept[kind], l, change))} />
              : <p className="text-[13px] text-muted">None for this model yet.</p>}
            {view?.folder && <button type="button" title="A .safetensors file from this computer. The Hub copies it to your ComfyUI" onClick={() => addLora(takes.loras!)} className="flex h-8 items-center justify-center gap-1 rounded-lg border border-dashed border-line text-[12px] text-muted hover:border-muted hover:text-ink"><Plus size={13} aria-hidden />Add a LoRA</button>}
          </Part>}
          {takes.seed && <Part title="Seed">
            <div><div className="mb-1 flex h-5 items-center gap-3 text-[13px]" title="The same seed with the same words and settings gives the same picture"><span className="flex-1 text-[12px] text-muted">{wishes.seed === null ? 'Another one each time' : 'The same each time'}</span>
              <Small title="Use the seed of the last one again" disabled={last === null || last === wishes.seed} onClick={() => set({ seed: last })}><Repeat size={12} aria-hidden />Last one</Small>
              <Small title="Another one each time" disabled={wishes.seed === null} onClick={() => set({ seed: null })}><Dices size={13} aria-hidden />Random</Small></div>
              <Input aria-label="Seed" inputMode="numeric" placeholder="Random" value={wishes.seed ?? ''} onChange={(e) => { const digits = e.target.value.replaceAll(/\D/g, '').slice(0, 15); set({ seed: digits ? Number(digits) : null }); }} /></div>
          </Part>}
          {takes.negative_prompt && <Part title="Negative prompt">
            <textarea aria-label="Negative prompt" rows={3} placeholder="What must not be in it" value={wishes.negative} onChange={(e) => set({ negative: e.target.value.slice(0, 2000) })} className="block w-full resize-y rounded-lg border border-line bg-bg px-3 py-2 text-[13px] placeholder:text-muted/70 focus:border-accent focus:outline-none" />
            {cfg === 1 && <p className="text-[12px] text-warn">! With a CFG of 1 the model does not look at it.</p>}
          </Part>}
        </>}
        {takes && !takes.steps && !takes.seed && <p className="border-t border-line px-4 py-3.5 text-[13px] text-muted">This is all that can be set for this model.</p>}
      </div>
    </aside>
  );
}
