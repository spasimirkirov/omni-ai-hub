import { Blend } from 'lucide-react';
import { useEffect, useState, useSyncExternalStore } from 'react';
import * as api from './api.ts';
import { chosenOf, fitting, kindOf, lorasFor } from './loraPick.ts';
import type { Picks } from './loraPick.ts';
import type { LorasView } from './types.ts';
import { useHub } from './state.tsx';
import { Button, cx, IconButton, Popover } from './ui.tsx';

let picks: Picks = {};
const listeners = new Set<() => void>();
const put = (next: Picks) => { picks = next; listeners.forEach((l) => l()); };
const usePicks = () => useSyncExternalStore((l) => { listeners.add(l); return () => listeners.delete(l); }, () => picks);

/** The part of a request that says which LoRAs. */
export async function pickedLoras(model: string, change: boolean) {
  return Object.keys(picks).length ? lorasFor(await api.lorasView(), model, picks, change) : {};
}

const name = (id: string) => id.replaceAll(/[-_]+/g, ' ');

/** The LoRAs for this model: one press and it works on the next picture. The Hub adds the words it listens to. */
export default function LoraPick({ model, change, visible, disabled, small }: { model: string; change: boolean; visible: boolean; disabled?: boolean; /** Behind one button, for the chat. */ small?: boolean }) {
  const { go } = useHub();
  const [view, setView] = useState<LorasView | null>(null);
  const chosen = usePicks();
  useEffect(() => { if (visible) void api.lorasView().then(setView, () => {}); }, [visible, model]);
  const kind = kindOf(view, model);
  const there = fitting(view, model);
  if (!kind || (small && !there.length)) return null;
  const now = chosenOf(view, model, chosen);
  const active = there.filter((l) => l.id in now && !(change && l.adult));
  const set = (id: string, strength: number | null) => { const { [id]: _, ...rest } = now; put({ ...picks, [kind]: strength === null ? rest : { ...rest, [id]: strength } }); };
  const chips = (
    <div role="group" aria-label="LoRAs for the next picture" className="flex max-h-32 flex-wrap gap-1.5 overflow-y-auto">
      {there.map((l) => {
        const off = disabled || (change && l.adult);
        const on = active.includes(l);
        return (
          <button key={l.id} type="button" aria-pressed={on} disabled={off} onClick={() => set(l.id, on ? null : l.strength)}
            title={change && l.adult ? 'Those for adults are used for new pictures only.' : `${l.id}${l.words ? `. The Hub adds its words: ${l.words}` : ''}`}
            className={cx('max-w-full truncate rounded-full border px-3 py-1 text-[13px] transition-colors disabled:opacity-40', on ? 'border-accent bg-accent-soft text-accent' : 'border-line text-muted enabled:hover:border-muted enabled:hover:text-ink')}>{name(l.id)}{l.adult && ' 18+'}</button>);
      })}
      {!there.length && <Button look="quiet" className="!px-0 !py-0 text-[13px]" onClick={() => go('providers', 'images', 'comfyui')}>None for this model yet. Get some in ComfyUI, Get LoRAs</Button>}
    </div>
  );
  const strengths = active.length > 0 && active.map((l) => (
    <label key={l.id} className="flex items-center gap-3 px-1 py-1.5 text-[13px]"><span className="min-w-0 flex-1 truncate">{name(l.id)}</span>
      <input type="range" min={0.1} max={1.5} step={0.05} value={now[l.id]} aria-label={`How strong ${l.id} is`} className="w-32 accent-accent" onChange={(e) => set(l.id, Number(e.target.value))} />
      <span className="w-10 text-right tabular-nums text-muted">{Math.round(now[l.id]! * 100)}%</span></label>));
  const usual = <Button look="quiet" className={cx('!px-1 !py-0 text-[13px]', !chosen[kind] && 'invisible')} title="Those that are on under Providers, ComfyUI, LoRAs" onClick={() => { const { [kind]: _, ...rest } = picks; put(rest); }}>Back to the usual</Button>;
  if (small) return (
    <Popover className="!-left-40 w-[400px] !p-3" button={(open, flip) => <IconButton icon={Blend} name="LoRAs for the next picture" disabled={disabled} on={open || active.length > 0} aria-expanded={open} onClick={flip}><span aria-hidden className="text-[13px]">LoRAs{active.length > 0 && ` · ${active.length}`}</span></IconButton>}>
      <div className="mb-2 flex h-6 items-center"><p className="flex-1 text-[13px] text-muted">Press one and it is used</p>{usual}</div>{chips}{strengths && <div className="mt-2 border-t border-line pt-1">{strengths}</div>}
    </Popover>
  );
  return (
    <div>
      <div className="mb-1.5 flex h-6 items-center gap-1"><b className="flex-1 text-[13px]">LoRAs</b>{usual}
        <Popover className="right-0 !left-auto w-80" button={(open, flip) => <button type="button" disabled={!active.length} aria-expanded={open} onClick={flip} className="px-1 text-[13px] text-muted hover:text-ink disabled:invisible">How strong</button>}>{strengths || null}</Popover></div>
      {chips}
    </div>
  );
}
