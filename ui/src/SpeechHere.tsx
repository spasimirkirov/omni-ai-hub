import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { lookAtDownloads, saysOf, useDownload, useWork, work } from './working.ts';
import { download as inBytes } from './Progress.tsx';
import type { Provider, SpeechView } from './types.ts';
import { Button, Card, cx, Field, Loading, Note, Select } from './ui.tsx';

const names = new Intl.DisplayNames(['en'], { type: 'language' });
/** The ones Whisper knows best. A program may ask for any other; Cohere Nano says so when it does not know one. */
const LANGUAGES = 'ar bg cs da de el en es et fi fr he hi hr hu id it ja ko lt lv mk ms nl no pl pt ro ru sk sl sr sv th tr uk vi zh'.split(' ')
  .map((code) => [code, names.of(code) ?? code] as const).sort((a, b) => a[1].localeCompare(b[1]));
const mine = () => { const code = navigator.language.split('-')[0]!; return LANGUAGES.some(([known]) => known === code) ? code : ''; };

/** A voice or hearing engine of this computer: what it runs on, and its download. `onAdd` while it is not added;
 *  `onAdded` is only for who still looks at this page. */
export function SpeechHere({ engine, name, onAdd, onAdded }: { engine: string; name: string; onAdd?: () => Promise<Provider>; onAdded?: (p: Provider) => void }) {
  const key = `speech/${engine}`;
  const [job, got] = [useWork(key), useDownload(key)];
  const [view, setView] = useState<SpeechView | null>(null);
  const [picked, setPicked] = useState('');
  const [spoken, setSpoken] = useState<string | null>(null);
  const [error, setError] = useState('');
  const busy = job.busy || got?.state === 'now';
  const look = useCallback(() => api.speechView(engine).then(setView, (e) => setError(api.errorText(e))), [engine]);
  useEffect(() => { void look(); }, [look, busy]);
  // It was seen going on here, and now it is there.
  const going = useRef(false);
  useEffect(() => {
    if (going.current && !job.busy && job.result) onAdded?.(job.result as Provider);
    going.current = job.busy;
  }, [job, onAdded]);
  if (!view) return error ? <Note tone="bad">{error}</Note> : <Loading steps={[['here', `Looking for ${name} on this computer`]]} found={{}} />;
  const device = picked || view.runs_on;
  // Not added yet: the language of this computer is a good guess, and it is seen.
  const language = spoken ?? (view.language || (onAdd ? mine() : ''));
  const speak = async (code: string) => {
    setSpoken(code);
    if (!onAdd) await api.speechLanguage(code).catch((e) => setError(api.errorText(e)));
  };
  const go = () => {
    setError('');
    void work(key, async () => {
      if (device !== view.runs_on) await api.speechRunOn(engine, device);
      if (onAdd && view.language !== null) await api.speechLanguage(language);
      return onAdd?.();
    }).then(() => setPicked(''));
    setTimeout(() => void lookAtDownloads(), 300);
  };
  const part = got?.state === 'now' && !got.note && got.size > 0 ? (100 * got.done) / got.size : null;
  const problem = error || job.error;
  return (
    <Card title="Runs on">
      <div role="radiogroup" aria-label="Runs on" className="flex flex-col gap-1">
        {view.devices.map((d) => (
          <label key={d.id} className="flex cursor-pointer items-start gap-3 rounded-lg px-2 py-1.5 hover:bg-raised">
            <input type="radio" name="runs-on" className="mt-1" disabled={busy} checked={device === d.id} onChange={() => setPicked(d.id)} />
            <span><b>{d.name}</b>{!onAdd && d.id === view.runs_on && <span className="ml-2 text-[13px] text-good">● Now</span>}<span className="block text-[13px] text-muted">{d.note}</span></span>
          </label>
        ))}
      </div>
      {view.language !== null && (
        <div className="mt-3 max-w-xs">
          <Field label="You speak" hint="It understands much better when it knows. A program can name another one.">{(id) => (
            <Select id={id} value={language} disabled={busy} onChange={(e) => void speak(e.target.value)}>
              <option value="">Any language, it finds out</option>{LANGUAGES.map(([code, name]) => <option key={code} value={code}>{name}</option>)}
            </Select>
          )}</Field>
        </div>
      )}
      <div className="mt-3 flex min-h-9 items-center gap-3">
        {(onAdd || device !== view.runs_on) && <Button look="main" busy={busy} onClick={go}>{onAdd ? `Download and add ${name}` : 'Use this'}</Button>}
        {busy && <>
          <span className="h-2 w-64 overflow-hidden rounded-full bg-raised"><span className={cx('block h-full rounded-full bg-accent', part === null && 'going')} style={{ width: `${part ?? 33}%` }} /></span>
          <span role="status" className="text-[13px] text-muted tabular-nums">{got?.note || saysOf(got, job)}{part !== null && part < 100 && ` · ${inBytes(got!.done)} of ${inBytes(got!.size)}`}</span>
          {got?.can_stop && <Button onClick={() => void api.downloadStop(got.id)}>Stop</Button>}
          <span className="text-[13px] text-muted">You can leave this page: it goes on.</span>
        </>}
      </div>
      {problem && !busy && <div className="mt-3"><Note tone="bad"><span className="whitespace-pre-wrap select-text">{problem}</span></Note></div>}
    </Card>
  );
}
