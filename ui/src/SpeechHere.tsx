import { useCallback, useEffect, useState } from 'react';
import * as api from './api.ts';
import { gigabytes } from './live.ts';
import type { SpeechView } from './types.ts';
import { Button, Card, Field, Loading, Note, Select } from './ui.tsx';

const names = new Intl.DisplayNames(['en'], { type: 'language' });
/** The ones Whisper knows best. A program may ask for any other. */
const LANGUAGES = 'ar bg cs da de el en es et fi fr he hi hr hu id it ja ko lt lv mk ms nl no pl pt ro ru sk sl sr sv th tr uk vi zh'.split(' ')
  .map((code) => [code, names.of(code) ?? code] as const).sort((a, b) => a[1].localeCompare(b[1]));
const mine = () => { const code = navigator.language.split('-')[0]!; return LANGUAGES.some(([known]) => known === code) ? code : ''; };

/** A voice or hearing engine of this computer: what it runs on, and its download. `onAdd` while it is not added. */
export function SpeechHere({ engine, name, onAdd }: { engine: string; name: string; onAdd?: () => Promise<void> }) {
  const [view, setView] = useState<SpeechView | null>(null);
  const [picked, setPicked] = useState('');
  const [spoken, setSpoken] = useState<string | null>(null);
  const [state, setState] = useState({ busy: false, error: '' });
  const look = useCallback(() => api.speechView(engine).then(setView, (e) => setState({ busy: false, error: api.errorText(e) })), [engine]);
  useEffect(() => {
    void look();
    if (!state.busy) return;
    const timer = setInterval(() => void look(), 700);
    return () => clearInterval(timer);
  }, [look, state.busy]);
  if (!view) return state.error ? <Note tone="bad">{state.error}</Note> : <Loading steps={[['here', `Looking for ${name} on this computer`]]} found={{}} />;
  const device = picked || view.runs_on;
  // Not added yet: the language of this computer is a good guess, and it is seen.
  const language = spoken ?? (view.language || (onAdd ? mine() : ''));
  const speak = async (code: string) => {
    setSpoken(code);
    if (!onAdd) await api.speechLanguage(code).catch((e) => setState({ busy: false, error: api.errorText(e) }));
  };
  const go = async () => {
    setState({ busy: true, error: '' });
    try {
      if (device !== view.runs_on) await api.speechRunOn(engine, device);
      if (onAdd && view.language !== null) await api.speechLanguage(language);
      await onAdd?.();
      setState({ busy: false, error: '' });
    } catch (e) { setState({ busy: false, error: api.errorText(e) }); }
    setPicked('');
  };
  const { note, done, size } = view.progress;
  return (
    <Card title="Runs on">
      <div role="radiogroup" aria-label="Runs on" className="flex flex-col gap-1">
        {view.devices.map((d) => (
          <label key={d.id} className="flex cursor-pointer items-start gap-3 rounded-lg px-2 py-1.5 hover:bg-raised">
            <input type="radio" name="runs-on" className="mt-1" disabled={state.busy} checked={device === d.id} onChange={() => setPicked(d.id)} />
            <span><b>{d.name}</b>{!onAdd && d.id === view.runs_on && <span className="ml-2 text-[13px] text-good">● Now</span>}<span className="block text-[13px] text-muted">{d.note}</span></span>
          </label>
        ))}
      </div>
      {view.language !== null && (
        <div className="mt-3 max-w-xs">
          <Field label="You speak" hint="It understands much better when it knows. A program can name another one.">{(id) => (
            <Select id={id} value={language} disabled={state.busy} onChange={(e) => void speak(e.target.value)}>
              <option value="">Any language, it finds out</option>{LANGUAGES.map(([code, name]) => <option key={code} value={code}>{name}</option>)}
            </Select>
          )}</Field>
        </div>
      )}
      <div className="mt-3 flex min-h-9 items-center gap-3">
        {(onAdd || device !== view.runs_on) && <Button look="main" busy={state.busy} onClick={() => void go()}>{onAdd ? `Download and add ${name}` : 'Use this'}</Button>}
        {state.busy && <span role="status" className="text-[13px] text-muted">{note || 'One moment'}{size ? `: ${gigabytes(done)} of ${gigabytes(size)}` : '…'}</span>}
      </div>
      {state.error && <div className="mt-3"><Note tone="bad"><span className="whitespace-pre-wrap select-text">{state.error}</span></Note></div>}
    </Card>
  );
}
