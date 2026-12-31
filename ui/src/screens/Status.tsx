import { Gauge, ListChecks } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import * as api from '../api.ts';
import { Step, useDoings } from '../Doings.tsx';
import { gigabytes } from '../live.ts';
import { SERVICE_LABELS } from '../logic.ts';
import { Sections } from '../Sections.tsx';
import type { Loaded, Status } from '../types.ts';
import { useHub } from '../state.tsx';
import { appName } from './Home.tsx';
import { Button, Card, Note, Screen, Select, Toggle } from '../ui.tsx';

const keyOf = (m: Loaded) => `${m.engine}/${m.id}`;

const choices = (usual: number[], now: number) => (usual.includes(now) ? usual : [...usual, now].sort((a, b) => a - b));

/** What was seen last: shown at once, until the new look is ready. */
let last: Status | null = null;

/** What is loaded on this computer now, and what fills its graphics card. */
export default function StatusScreen() {
  const { all, reload } = useHub();
  const [now, setNow] = useState(last);
  // One that was unloaded keeps its line until the page is opened again: nothing moves under the mouse.
  const steps = useDoings(1000).slice(-12).reverse();
  const seen = useRef(new Map((last?.loaded ?? []).map((m) => [keyOf(m), m])));
  const [open, setOpen] = useState<Awaited<ReturnType<typeof api.programsOpen>>>([]);
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const look = () => { void api.programsOpen().then(setOpen, () => {}); return api.status().then((s) => { s.loaded.forEach((m) => seen.current.set(keyOf(m), m)); last = s; setNow(s); }, (e) => setError(api.errorText(e))); };
  useEffect(() => {
    void look();
    const timer = setInterval(() => { if (!document.hidden) void look(); }, 4000);
    return () => clearInterval(timer);
  }, []);
  const unload = async (which: Loaded[], key: string) => {
    setBusy(key);
    setError('');
    const problems: string[] = [];
    for (const m of which) await api.unload(m.engine, m.id).catch((e) => problems.push(api.errorText(e)));
    // The card needs a moment until it says so.
    await new Promise((resolve) => setTimeout(resolve, 1200));
    await look();
    setError(problems.join('\n'));
    setBusy('');
  };
  const change = (what: Parameters<typeof api.saveSettings>[0]) => void api.saveSettings(what).then(reload, (e) => setError(api.errorText(e)));
  if (!now) return <Screen title="Hardware Usage" about="What is loaded on this computer now.">{error ? <Note tone="bad">{error}</Note> : <p className="text-muted">Looking…</p>}</Screen>;
  const here = new Set(now.loaded.map(keyOf));
  const lines = [...seen.current.values()].map((m) => now.loaded.find((l) => keyOf(l) === keyOf(m)) ?? m);
  const { card } = now;
  const full = card ? Math.min(100, Math.round((100 * card.used) / card.total)) : 0;
  return (
    <Screen title="Hardware Usage" about="What is loaded on this computer now. An unloaded model loads again by itself at the next question.">
      <Sections label="Parts of Hardware Usage" parts={[
        { id: 'now', title: 'Loaded now', icon: Gauge, body: <div className="flex flex-col gap-5 pt-3">
      {card && (
        <Card title="Graphics memory" side={<span className="text-muted">{card.name}</span>}>
          <p className="mb-2 tabular-nums"><b className="text-[20px]">{gigabytes(card.used)}</b> <span className="text-muted">of {gigabytes(card.total)} in use · {gigabytes(card.total - card.used)} free</span></p>
          <div role="meter" aria-label="Graphics memory in use" aria-valuenow={full} aria-valuemin={0} aria-valuemax={100} className="h-2 overflow-hidden rounded-full bg-raised">
            <div className={full > 92 ? 'h-full bg-warn' : 'h-full bg-accent'} style={{ width: `${full}%` }} />
          </div>
        </Card>
      )}
      {open.length > 0 && (
        <Card title="Open programs">
          <ul>{open.map((p) => (
            <li key={p.app} className="flex h-10 items-center gap-4 border-t border-line first:border-0"><b className="min-w-0 flex-1 truncate">{appName(all.apps, p.app)}</b>
              <span className="text-muted">{!p.needs ? 'Keeps its models while it is open' : p.needs.length ? `Needs now: ${p.needs.map((n) => (SERVICE_LABELS as Record<string, string>)[n] ?? n).join(', ')}` : 'Idle'}</span></li>
          ))}</ul>
        </Card>
      )}
      <Card title="Loaded models" side={<Button busy={busy === 'all'} disabled={!now.loaded.length || !!busy} onClick={() => void unload(now.loaded, 'all')}>Unload all</Button>}>
        {!lines.length && <p className="text-muted">Nothing is loaded now.</p>}
        <ul>
          {lines.map((m) => {
            const key = keyOf(m);
            const on = here.has(key);
            return (
              <li key={key} className="flex h-14 items-center gap-4 border-t border-line first:border-0">
                <span className="min-w-0 flex-1"><b className="block truncate" title={m.name}>{m.name}</b><span className="block truncate text-[13px] text-muted">{[m.program, m.about].filter(Boolean).join(' · ')}</span></span>
                <span className="text-muted tabular-nums">{on && (m.held > 0 ? `${gigabytes(m.held)} of the card` : m.ram > 0 && `${gigabytes(m.ram)} of RAM`)}</span>
                <Button className="w-28" busy={busy === key} disabled={!on || !!busy} onClick={() => void unload([m], key)}>{on ? 'Unload' : 'Unloaded'}</Button>
              </li>
            );
          })}
        </ul>
        <div className="mt-3 flex items-center gap-4 border-t border-line pt-4">
          <p className="min-w-0 flex-1">One model for each thing<span className="block text-[13px] text-muted">When another chat model answers, the one before it is unloaded. While ComfyUI makes a picture or a video, all others leave the card, voices and hearing too, and come back right after it.</span></p>
          <Toggle label="One model for each thing" on={all.make_room} onChange={(on) => void api.saveSettings({ makeRoom: on }).then(reload, (e) => setError(api.errorText(e)))} />
        </div>
        <div className="mt-3 flex items-center gap-4 border-t border-line pt-4">
          <p className="min-w-0 flex-1">Leave the memory when idle<span className="block text-[13px] text-muted">Voices, hearing and a ComfyUI started by the Hub. They load again at the next question. Ollama and LM Studio decide for themselves. What a program needs for a conversation stays until its end, and leaves soon after it.</span></p>
          <div className="w-40"><Select aria-label="Leave the memory when idle" value={all.rest_minutes} onChange={(e) => change({ restMinutes: Number(e.target.value) })}>
            {choices([2, 5, 10, 15, 30, 60], all.rest_minutes).map((n) => <option key={n} value={n}>after {n} minutes</option>)}
          </Select></div>
        </div>
        <div className="mt-3 flex items-center gap-4 border-t border-line pt-4">
          <p className="min-w-0 flex-1">Voices and hearing on the processor<span className="block text-[13px] text-muted">Only for those you let run there. Fewer threads are quieter and slower. Counts from the next time one starts.</span></p>
          <div className="w-40"><Select aria-label="Threads for voices and hearing on the processor" value={all.speech_threads} onChange={(e) => change({ speechThreads: Number(e.target.value) })}>
            {choices([1, 2, 4, 6, 8], all.speech_threads).map((n) => <option key={n} value={n}>{n === 1 ? '1 thread' : `${n} threads`}</option>)}
          </Select></div>
        </div>
        {error && <p role="alert" className="mt-2 whitespace-pre-wrap text-bad">{error}</p>}
      </Card>
      {card && now.programs.length > 0 && (
        <Card title="What fills the graphics card">
          <ul>
            {[...now.programs, { name: 'Windows and small programs', held: now.rest }].map((p) => (
              <li key={p.name} className="flex h-9 items-center gap-3 border-t border-line first:border-0">
                <span className="w-56 shrink-0 truncate" title={p.name}>{p.name}</span>
                <span className="h-1.5 min-w-0 flex-1 overflow-hidden rounded-full bg-raised"><span className="block h-full bg-accent" style={{ width: `${Math.min(100, (100 * p.held) / card.total)}%` }} /></span>
                <span className="w-20 shrink-0 text-right text-muted tabular-nums">{gigabytes(p.held)}</span>
              </li>
            ))}
          </ul>
        </Card>
      )}
        </div> },
        { id: 'does', title: 'What the Hub does', icon: ListChecks, body: <div className="pt-3"><Card>
        <ul>
          {steps.length ? steps.map((d) => <Step key={d.id} step={d} side={`${d.app ? `${appName(all.apps, d.app)} · ` : ''}${new Date(d.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' })}`} />) : <li className="text-muted">Nothing since it started.</li>}
        </ul>
      </Card></div> },
      ]} />
    </Screen>
  );
}
