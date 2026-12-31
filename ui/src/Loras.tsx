import { useCallback, useEffect, useState } from 'react';
import type { CSSProperties } from 'react';
import * as api from './api.ts';
import { Trash2 } from 'lucide-react';
import type { Lora, LorasView } from './types.ts';
import { addedText } from './addLoras.ts';
import { DeleteFiles } from './Comfy.tsx';
import { AllSwitches, PickAll, Tick, usePicked } from './Table.tsx';
import { Button, Card, Input, Select, Toast, Toggle } from './ui.tsx';

/** The LoRAs of the user's ComfyUI, those for the model in use first. */
export default function Loras({ using }: { using: string }) {
  const [view, setView] = useState<LorasView | null>(null);
  const [error, setError] = useState('');
  const [good, setGood] = useState('');
  const [adding, setAdding] = useState<string | null>(null);
  const [open, setOpen] = useState('');
  const [going, setGoing] = useState<Lora[]>([]);
  const look = useCallback(() => api.lorasView().then(setView, (e) => setError(api.errorText(e))), []);
  useEffect(() => { void look(); const timer = setInterval(() => { if (!document.hidden) void look(); }, 5000); return () => clearInterval(timer); }, [look]);
  const picked = usePicked((view?.loras ?? []).filter((l) => !l.helper).map((l) => l.id));
  if (!view) return error ? <Toast onClose={() => setError('')}>{error}</Toast> : <Card><p className="text-muted">Reading your LoRAs…</p></Card>;
  const run = (job: Promise<void>) => void job.then(look, (e) => setError(api.errorText(e)));
  const save = (l: Lora) => api.loraSet(l.id, { on: l.on, strength: Math.round(l.strength * 100), words: l.words });
  const set = (l: Lora, change: Partial<Lora>) => {
    const next = { ...l, ...change };
    setView({ ...view, loras: view.loras.map((x) => (x.id === l.id ? next : x)) });
    run(change.for === undefined ? save(next) : api.loraSet(l.id, { on: next.on, strength: Math.round(next.strength * 100), words: next.words, base: change.for }));
  };
  const every = (ids: string[], on: boolean) => {
    const next = view.loras.map((l) => (ids.includes(l.id) ? { ...l, on } : l));
    setView({ ...view, loras: next });
    run((async () => { for (const l of next) if (ids.includes(l.id)) await save(l); })());
  };
  /** Files from this computer, for one kind of model; '' = as the files say. */
  const add = async (base: string) => {
    setAdding(base);
    try {
      const got = await api.loraAdd(base);
      await look();
      if (got.length) setGood(addedText(got, base, view.bases));
    } catch (e) { setError(api.errorText(e)); } finally { setAdding(null); }
  };
  const now = view.models.find(([id]) => using.endsWith(`/${id}`))?.[1];
  const own = view.loras.filter((l) => !l.helper);
  const helpers = view.loras.filter((l) => l.helper);
  const have = new Set(view.models.map(([, of]) => of));
  // Files for models the Hub does not offer: they can be used with a model of the user's own, and deleted.
  const known = new Set(view.bases.map(([id]) => id));
  const old = [...new Set(own.map((l) => l.for).filter((id) => !known.has(id)))].map((id): [string, string] => [id, id === 'sd15' ? 'Stable Diffusion 1.5' : 'Stable Diffusion XL']);
  const groups = [...view.bases.filter(([id]) => own.some((l) => l.for === id) || (id && have.has(id))).sort((a, b) => Number(b[0] === now) - Number(a[0] === now)), ...old];
  /** The boxes of one kind of model. */
  const within = (base: string) => {
    const ids = own.filter((l) => l.for === base).map((l) => l.id);
    const list = ids.filter(picked.has);
    const all = ids.length > 0 && list.length === ids.length;
    return { ...picked, list, all, none: !ids.length, every: () => (all ? ids : ids.filter((id) => !picked.has(id))).forEach(picked.toggle) };
  };
  const trash = (which: Lora[], what: string) => view.folder && <button type="button" aria-label={what} title={what} onClick={() => setGoing(which)} className="cursor-pointer rounded p-1.5 text-muted hover:text-bad"><Trash2 size={15} aria-hidden /></button>;
  return (
    <div className="flex flex-col gap-4">
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
      {good && <Toast tone="good" onClose={() => setGood('')}>{good}</Toast>}
      <Card title="LoRAs" side={<><Button disabled={!view.folder} onClick={() => run(api.lorasFolder())}>Open the folder</Button><Button look="main" busy={adding === ''} disabled={!view.folder || adding !== null} onClick={() => void add('')}>Add files</Button></>}>
        <p className="text-muted">Small files that teach a model a style, a character or a thing. One works only with the kind of model it was made for. Those that are on are added to every picture made with that model, also for your programs. Add your own files (.safetensors) here, under the model they are for. The Hub copies them to your ComfyUI, and they stay off until you turn them on.</p>
      </Card>
      {!own.length && !groups.length && <Card><p className="text-muted">You have none yet. Press Add files, or look under Get LoRAs.</p></Card>}
      {groups.map(([base, name]) => {
        const with_ = view.models.filter(([, of]) => of === base).map(([id]) => id);
        return (
          <Card key={base} title={base ? `For ${name}` : 'Not recognised'} side={<>{own.filter((l) => l.for === base).length > 1 && <>{base && (known.has(base) || have.has(base)) && <AllSwitches rows={own.filter((l) => l.for === base)} onSwitch={every} />}<PickAll disabled={!view.folder} picked={within(base)} /><Button disabled={!view.folder || !within(base).list.length} onClick={() => setGoing(own.filter((l) => l.for === base && picked.has(l.id)))}>Delete selected</Button></>}{base && known.has(base) && <Button busy={adding === base} disabled={!view.folder || adding !== null} aria-label={`Add a LoRA for ${name}`} onClick={() => void add(base)}>Add a LoRA</Button>}</>}>
            <p className="-mt-1 mb-2 text-[13px] text-muted">{!base ? 'Say which model each one is for, under Change.' : base === now ? 'For the model you use now.' : with_.length ? `Used when a picture is made with ${with_.join(', ')}.` : known.has(base) ? 'You have no such model turned on.' : 'The Hub does not offer such models. Delete these, or say under Change which other model one is for.'}</p>
            <ul>{own.filter((l) => l.for === base).map((l) => (
              <li key={l.id} className="border-t border-line py-2">
                <div className="flex min-h-8 items-center gap-3">
                  {view.folder && own.filter((x) => x.for === base).length > 1 && <Tick name={`Select ${l.id}`} on={picked.has(l.id)} onChange={() => picked.toggle(l.id)} />}
                  <Toggle label={l.id} on={l.on} disabled={!base || (!known.has(base) && !have.has(base))} onChange={(on) => set(l, { on })} />
                  <span className="min-w-0 flex-1 truncate" title={l.id}>{l.id}{l.words && <span className="ml-2 text-[13px] text-muted">{l.words}</span>}</span>
                  <input type="range" min={0.1} max={1.5} step={0.05} value={l.strength} aria-label={`How strong ${l.id} is`} className="slider w-36" style={{ '--at': `${((l.strength - 0.1) / 1.4) * 100}%` } as CSSProperties}
                    onChange={(e) => setView({ ...view, loras: view.loras.map((x) => (x.id === l.id ? { ...x, strength: Number(e.target.value) } : x)) })}
                    onPointerUp={(e) => set(l, { strength: Number(e.currentTarget.value) })} onKeyUp={(e) => set(l, { strength: Number(e.currentTarget.value) })} />
                  <span className="w-12 text-right text-[13px] tabular-nums text-muted">{Math.round(l.strength * 100)}%</span>
                  <Button look="quiet" className="w-20 text-[13px]" aria-label={`Change ${l.id}`} onClick={() => setOpen(open === l.id ? '' : l.id)}>{open === l.id ? 'Done' : 'Change'}</Button>
                  {trash([l], `Delete ${l.id}`)}
                </div>
                {open === l.id && <div className="mt-2 flex flex-wrap items-center gap-3 pl-12">
                  <Input aria-label="Its words" className="!w-80" placeholder="Words it listens to, if it has any" defaultValue={l.words} onBlur={(e) => { if (e.target.value.trim() !== l.words) set(l, { words: e.target.value.trim() }); }} />
                  <Select aria-label="For which model" className="!w-60" value={l.for} onChange={(e) => set(l, { for: e.target.value })}>{!known.has(l.for) && <option value={l.for} disabled>{name}</option>}{view.bases.map(([id, n]) => <option key={id} value={id}>{n}</option>)}</Select>
                </div>}
              </li>
            ))}</ul>
            {!own.some((l) => l.for === base) && <p className="border-t border-line pt-3 text-muted">None yet.</p>}
          </Card>
        );
      })}
      {helpers.length > 0 && <Card title="Helpers"><p className="mb-2 text-[13px] text-muted">These only make a model faster. The Hub uses them by itself when they fit.</p>
        <ul>{helpers.map((l) => <li key={l.id} className="flex items-center gap-3 border-t border-line py-1.5"><span className="min-w-0 flex-1 truncate" title={l.id}>{l.id}</span>{trash([l], `Delete ${l.id}`)}</li>)}</ul></Card>}
      {going.length > 0 && <DeleteFiles title={going.length === 1 ? `Delete ${going[0]!.id}?` : `Delete ${going.length} LoRAs?`} files={going.map((l) => ({ name: l.id, path: l.id, size: l.size, kind: 'LoRA' }))} run={() => api.lorasDelete(going.map((l) => l.id)).finally(look)} onClose={() => setGoing([])} />}
    </div>
  );
}
