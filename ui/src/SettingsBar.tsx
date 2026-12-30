import { Dices, Eye, EyeOff, ImagePlus, PanelRightClose, Repeat, RotateCcw, SlidersHorizontal } from 'lucide-react';
import { useEffect, useRef, useState, useSyncExternalStore } from 'react';
import type { ReactNode } from 'react';
import * as api from './api.ts';
import { dataUrl, readFile } from './files.ts';
import { choices, inUse } from './logic.ts';
import type { Choice } from './logic.ts';
import { useHub } from './state.tsx';
import type { Everything, Lora, LorasView, Range, Takes } from './types.ts';
import { cx, Input, Mark, ModelSelect, Toggle } from './ui.tsx';
import { fitting, NOTHING, readWishes, SHAPES, sizeOf, stateOf, wanted, withPick } from './wishes.ts';
import type { Pick, Wishes } from './wishes.ts';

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
export function remember(kind: Making, seeds: number[]) { if (seeds.length) { lastSeed[kind] = seeds[0]!; tell(); } }

/** The models for it, the one that is used first. */
export function modelsFor(all: { uses: Everything['uses']; providers: Everything['providers']; aliases: Everything['aliases'] }, kind: Making): Choice[] {
  const first = inUse(all.uses, kind)[0] ?? '';
  const own = kept[kind].model;
  const chosen = own && own.over === first ? own.id : first;
  return choices(all.providers, all.aliases, kind).sort((a, b) => Number(b.id === chosen) - Number(a.id === chosen));
}

/** What the bar adds to a request. */
export async function asked(kind: Making, model: string, given: boolean, body: Record<string, unknown> = {}): Promise<Record<string, unknown>> {
  const [takes, view] = await Promise.all([api.modelOptions(model).catch(() => null), api.lorasView().catch(() => null)]);
  return takes ? wanted(takes, kept[kind], view?.loras ?? [], given, body) : {};
}

/** What the model takes, and the LoRAs there are. What was there before stays until the new is known, so that nothing jumps. */
export function useTakes(model: string, visible: boolean): { takes: Takes | null; view: LorasView | null } {
  const [now, setNow] = useState<{ takes: Takes | null; view: LorasView | null }>({ takes: null, view: null });
  useEffect(() => {
    if (!visible || !model) return;
    let current = true;
    void Promise.all([api.modelOptions(model).catch(() => null), api.lorasView().catch(() => null)]).then(([takes, view]) => { if (current) setNow({ takes, view }); });
    return () => { current = false; };
  }, [model, visible]);
  return now;
}

const Part = ({ title, side, children }: { title: string; side?: ReactNode; children: ReactNode }) => (
  <section className="flex flex-col gap-2 border-t border-line px-3.5 py-2.5 first:border-t-0">
    <div className="flex h-5 items-center justify-between gap-2"><h3 className="text-[13px] font-semibold">{title}</h3>{side}</div>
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
      <input type="range" aria-label={name} min={range.min} max={range.max} step={step} value={now} className="block w-full accent-accent" onChange={(e) => onChange(Number(e.target.value))} />
    </div>
  );
}

const BOX: Record<string, string> = { square: 'h-3.5 w-3.5', wide: 'h-3 w-4.5', tall: 'h-4.5 w-3', very_wide: 'h-2.5 w-5', very_tall: 'h-5 w-2.5' };

function Size({ takes, wishes, set, like }: { takes: Takes; wishes: Wishes; set: (change: Partial<Wishes>) => void; like: string }) {
  const scales = Object.keys(takes.sizes);
  const scale = scales.includes(wishes.scale) ? wishes.scale : scales.includes('normal') ? 'normal' : scales[0] ?? '';
  const shapes = SHAPES.filter(([id]) => takes.sizes[scale]?.[id]);
  const size = sizeOf(takes, wishes)?.replace('x', ' × ');
  const press = (on: boolean) => cx('rounded-lg border text-[12px] transition-colors', on ? 'border-accent bg-accent-soft text-accent' : 'border-line text-muted hover:border-muted hover:text-ink');
  return (
    <Part title="Size" side={<span className="text-[12px] text-muted tabular-nums">{wishes.shape ? size : like}</span>}>
      <div role="group" aria-label="Format" className="grid grid-cols-3 gap-1.5">
        {[['', 'Auto'], ...shapes].map(([id, name]) => (
          <button key={id} type="button" aria-pressed={wishes.shape === id} title={id ? takes.sizes[scale]![id!]!.replace('x', ' × ') : like} onClick={() => set({ shape: id! })} className={cx(press(wishes.shape === id), 'flex h-13 flex-col items-center justify-center gap-1')}>
            <span className="grid h-5 place-items-center" aria-hidden>{id ? <span className={cx('block rounded-[3px] border-[1.5px] border-current', BOX[id])} /> : <SlidersHorizontal size={14} />}</span>{name}
          </button>))}
      </div>
      {scales.length > 1 && <div role="group" aria-label="Resolution" className="flex gap-1.5">{scales.map((s) => <button key={s} type="button" aria-pressed={s === scale} onClick={() => set({ scale: s })} className={cx(press(s === scale), 'h-8 flex-1 capitalize')}>{s}</button>)}</div>}
    </Part>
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

/** Its small picture. One for adults is blurred until the eye is pressed; without one, a press gives it one. */
function Face({ lora, name }: { lora: Lora; name: string }) {
  const [src, setSrc] = useState(faces.get(lora.id) ?? '');
  const [open, setOpen] = useState(false);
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
  const veiled = lora.adult && !open;
  const does = src && lora.adult ? (veiled ? `Show the picture of ${name} (18+)` : 'Hide the picture') : `Choose a picture for ${name}`;
  return (
    <button type="button" aria-label={does} title={does} onClick={() => (src && lora.adult ? setOpen(!open) : file.current?.click())} className="group relative size-14 shrink-0 overflow-hidden rounded-lg bg-raised">
      {src ? <img src={src} alt="" className={cx('h-full w-full object-cover', veiled && 'scale-125 blur-md')} /> : <span className="grid h-full place-items-center"><Mark name={name} /></span>}
      <span className={cx('absolute inset-0 grid place-items-center bg-black/45 text-white', !(src && veiled) && 'opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100')}>{src && lora.adult ? (veiled ? <Eye size={18} aria-hidden /> : <EyeOff size={18} aria-hidden />) : <ImagePlus size={18} aria-hidden />}</span>
      <input ref={file} type="file" accept="image/png,image/jpeg,image/webp" hidden onChange={(e) => { void give(e.target.files?.[0]); e.target.value = ''; }} />
    </button>
  );
}

/** Everything of it is always there, on or off, so that a press moves nothing. */
function LoraLine({ lora, wishes, given, set }: { lora: Lora; wishes: Wishes; given: boolean; set: (change: Pick) => void }) {
  const is = stateOf(lora, wishes);
  const name = lora.id.replaceAll(/[-_]+/g, ' ');
  const barred = given && lora.adult;
  const on = is.on && !barred;
  return (
    <li className="flex flex-col gap-1.5 py-2" title={barred ? 'Those for adults are used for new ones only, never on a given picture.' : undefined}>
      <div className="flex items-center gap-2.5">
        <Face lora={lora} name={name} />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-2"><span className={cx('min-w-0 flex-1 truncate text-[13px]', on ? 'font-semibold' : 'text-muted')} title={lora.id}>{name}</span>
            {lora.adult && <span className="text-[11px] text-muted">18+</span>}
            <Toggle label={`Use ${name}`} on={on} disabled={barred} onChange={(next) => set({ on: next })} /></div>
          <div className={cx('mt-1.5 flex items-center gap-2', !on && 'opacity-40')}>
            <input type="range" aria-label={`How strong ${name} is`} disabled={!on} min={0.1} max={1.5} step={0.05} value={is.strength} className="min-w-0 flex-1 accent-accent" onChange={(e) => set({ strength: Number(e.target.value) })} />
            <span className="w-9 text-right text-[12px] text-muted tabular-nums">{Math.round(is.strength * 100)}%</span>
          </div>
        </div>
      </div>
      {lora.triggers.length > 0 && <div role="group" aria-label={`Trigger words of ${name}`} className={cx('flex flex-wrap gap-1', !on && 'opacity-40')}>
        {lora.triggers.map((word) => {
          const said = !is.off.includes(word);
          return <button key={word} type="button" disabled={!on} aria-pressed={said} title={said ? 'Goes into the prompt. Press to leave it out' : 'Left out. Press to put it in the prompt'} onClick={() => set({ off: said ? [...is.off, word] : is.off.filter((w) => w !== word) })}
            className={cx('max-w-full truncate rounded-full border px-2 py-0.5 text-[12px] transition-colors', said ? 'border-accent/60 bg-accent-soft text-accent' : 'border-line text-muted enabled:hover:text-ink')}>{word}</button>;
        })}
      </div>}
    </li>
  );
}

/** What the next picture or video is made with: only what this model takes. It folds to a narrow strip. */
export default function SettingsBar({ kind, place, visible, given, like, top, better }: {
  kind: Making; /** It remembers for each place whether it is folded. */ place: string; visible: boolean; given: boolean;
  /** What the size is when it is not chosen. */ like: string; top?: ReactNode;
  better: { on: boolean; set: (on: boolean) => void; writer: string; about?: string };
}) {
  const { all, go } = useHub();
  const wishes = useWishes(kind);
  const last = useSyncExternalStore(heard, () => lastSeed[kind]);
  const [open, setOpen] = useState(() => (localStorage.getItem(`bar-${place}`) ?? (place === 'chat' && window.innerWidth < 1400 ? 'no' : 'yes')) === 'yes');
  const options = modelsFor(all, kind);
  const model = options[0]?.id ?? '';
  const { takes, view } = useTakes(model, visible && open);
  const fold = (next: boolean) => { setOpen(next); localStorage.setItem(`bar-${place}`, next ? 'yes' : 'no'); };
  const set = (change: Partial<Wishes>) => put(kind, { ...wishes, ...change });
  const by = (which: 'steps' | 'cfg', value: number | undefined) => { const { [model]: _, ...rest } = wishes[which]; set({ [which]: value === undefined ? rest : { ...rest, [model]: value } }); };
  if (!open) return (
    <aside aria-label="Settings" className="border-l border-line bg-panel">
      <button type="button" aria-expanded={false} title="Settings of what you make" onClick={() => fold(true)} className="flex h-full w-11 flex-col items-center gap-3 pt-4 text-muted transition hover:bg-raised hover:text-ink"><SlidersHorizontal size={18} aria-hidden /><span className="text-[12px] [writing-mode:vertical-rl]">Settings</span></button>
    </aside>
  );
  const cfg = takes?.cfg && (wishes.cfg[model] ?? takes.cfg.usual);
  const loras = fitting(view?.loras ?? [], takes);
  const touched = JSON.stringify({ ...wishes, model: undefined }) !== JSON.stringify(NOTHING);
  return (
    <aside aria-label="Settings" className="flex w-[272px] min-h-0 flex-col border-l border-line bg-panel">
      <div className="flex h-12 shrink-0 items-center gap-1 border-b border-line pr-2 pl-4"><h2 className="flex-1 font-semibold">Settings</h2>
        <Small title="Everything as the model likes it; the model stays" disabled={!touched} onClick={() => put(kind, { ...NOTHING, ...(wishes.model && { model: wishes.model }) })}><RotateCcw size={12} aria-hidden />Reset</Small>
        <button type="button" aria-expanded title="Fold the settings" onClick={() => fold(false)} className="rounded-lg p-1.5 text-muted hover:bg-raised hover:text-ink"><PanelRightClose size={17} aria-hidden /><span className="sr-only">Fold the settings</span></button></div>
      <div className="thin min-h-0 flex-1 overflow-y-auto">
        {top && <div className="px-4 pt-3.5">{top}</div>}
        <Part title="Model"><ModelSelect label="Model" value={model} options={options.map((o) => ({ ...o, label: o.label.replace(/^workflow\//, '') }))} onChange={(id) => set({ model: id ? { id, over: inUse(all.uses, kind)[0] ?? '' } : undefined })} />
          <div className="flex items-center gap-2 text-[13px]" title={better.writer ? better.about ?? `${better.writer} corrects your words and writes them the way the model likes them.` : 'Choose a chat model first, under Models in use.'}>
            <span className="min-w-0 flex-1">Write my prompt better first<span className="block truncate text-[12px] text-muted">{better.writer ? `with ${better.writer.slice(better.writer.lastIndexOf('/') + 1)}` : 'needs a chat model'}</span></span>
            <Toggle label="Write my prompt better first" disabled={!better.writer} on={better.on && !!better.writer} onChange={better.set} />
          </div></Part>
        {takes && <>
          {Object.keys(takes.sizes).length > 0 && (kind === 'video' || !given) && <Size takes={takes} wishes={wishes} set={set} like={like} />}
          {(takes.n > 1 || takes.seconds) && <Part title={kind === 'video' ? 'Length' : 'How many'}>
            {takes.n > 1 && <Slide name="Pictures" range={{ min: 1, max: Math.min(10, takes.n), usual: 1 }} value={wishes.n} onChange={(n) => set({ n: n ?? 1 })} />}
            {takes.seconds && <Slide name="Seconds" range={takes.seconds} value={wishes.seconds} about="Longer takes much longer to make" onChange={(seconds) => set({ seconds })} />}
          </Part>}
          {takes.loras && <Part title="LoRAs" side={<span className="flex gap-3"><Small title="Those that are on under Providers, ComfyUI, LoRAs" disabled={!wishes.loras[takes.loras]} onClick={() => { const { [takes.loras!]: _, ...rest } = wishes.loras; set({ loras: rest }); }}><RotateCcw size={12} aria-hidden />Usual</Small><Small onClick={() => go('providers', kind, 'comfyui')}>Get more</Small></span>}>
            {loras.length ? <ul aria-label="LoRAs for this model" className="-my-1 divide-y divide-line">{loras.map((l) => <LoraLine key={l.id} lora={l} wishes={wishes} given={given} set={(change) => put(kind, withPick(kept[kind], l, change))} />)}</ul>
              : <p className="text-[13px] text-muted">None for this model yet.</p>}
          </Part>}
          {(takes.steps || takes.cfg || takes.seed) && <Part title="How it is made">
            {takes.steps && <Slide name="Steps" range={takes.steps} value={wishes.steps[model]} about="More steps take longer; past the usual they change little" onChange={(v) => by('steps', v)} />}
            {takes.cfg && <Slide name="CFG" step={0.5} range={takes.cfg} value={wishes.cfg[model]} about="How closely it follows the prompt" onChange={(v) => by('cfg', v)} />}
            {takes.seed && <div><div className="mb-1 flex h-5 items-center gap-3 text-[13px]" title="The same seed with the same words and settings gives the same picture"><span className="flex-1">Seed</span>
              <Small title="Use the seed of the last one again" disabled={last === null || last === wishes.seed} onClick={() => set({ seed: last })}><Repeat size={12} aria-hidden />Last one</Small>
              <Small title="Another one each time" disabled={wishes.seed === null} onClick={() => set({ seed: null })}><Dices size={13} aria-hidden />Random</Small></div>
              <Input aria-label="Seed" inputMode="numeric" placeholder="Random" value={wishes.seed ?? ''} onChange={(e) => { const digits = e.target.value.replaceAll(/\D/g, '').slice(0, 15); set({ seed: digits ? Number(digits) : null }); }} /></div>}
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
