import { FolderOpen, Square } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import { isFilm, isPicture, lastFrame, readFile, sizeOf, urlOf } from './files.ts';
import { choices, count, inUse, moment, money, seconds, SERVICE_LABELS } from './logic.ts';
import { makeFilm, makePictures, newJob, STOPPED } from './making.ts';
import LoraPick, { pickedLoras } from './LoraPick.tsx';
import { filmSize } from './pictures.ts';
import { asCurl } from './snippets.ts';
import { Step, useDoings } from './Doings.tsx';
import { ABILITY_ICONS } from './icons.tsx';
import { useHub } from './state.tsx';
import type { Everything } from './types.ts';
import { Button, Card, Copy, cx, Field, ModelSelect, Note, Select, TextArea, Toggle } from './ui.tsx';
import { useWork, Works } from './Works.tsx';

const SIZES = [['1024x1024', 'Square'], ['1216x832', 'Wide'], ['832x1216', 'Tall'], ['1344x768', 'Very wide'], ['768x1344', 'Very tall']];

/** Who writes the prompts better: the chat model in use, as for every program. */
function chatModel(all: Everything): string {
  const options = choices(all.providers, all.aliases, 'chat');
  const chosen = inUse(all.uses, 'chat')[0];
  return options.find((o) => o.id === chosen)?.id ?? '';
}

function Shown({ path }: { path: string }) {
  const src = useWork(path);
  if (src === null) return <p className="m-auto text-muted">This file is not there any more.</p>;
  if (!src) return null;
  return isFilm(path) ? <video key={path} controls autoPlay loop src={src} className="m-auto max-h-[calc(100vh-270px)] max-w-full rounded-lg" /> : <img src={src} alt="What is chosen" className="m-auto max-h-[calc(100vh-270px)] max-w-full rounded-lg object-contain" />;
}

interface Made { path: string; facts: string; asked: string }

/** Pictures, or videos: say what you want, for something new or for what is chosen. What was made is chosen next. */
export default function Studio({ film, visible, paths, look }: { film: boolean; visible: boolean; paths: string[]; look: () => Promise<void> }) {
  const { all, base, go } = useHub();
  const kind = film ? 'video' : 'images';
  const Icon = ABILITY_ICONS[kind];
  const [picked, setPicked] = useState('');
  const [prompt, setPrompt] = useState('');
  const [size, setSize] = useState(SIZES[0]![0]!);
  const [chosen, setChosen] = useState<string[]>([]);
  const [shown, setShown] = useState('');
  const [made, setMade] = useState<Made[]>([]);
  const [note, setNote] = useState('');
  const [error, setError] = useState('');
  const [better, setBetter] = useState(() => localStorage.getItem('improve') !== 'no');
  const [session] = useState(() => moment(new Date()));
  const job = useRef(newJob());
  const [before, setBefore] = useState(0);
  const steps = useDoings(400, !!note).filter((d) => d.id > before && (d.app === '' || d.app === 'playground'));
  useEffect(() => { if (visible) setBetter(localStorage.getItem('improve') !== 'no'); }, [visible]);

  const first = inUse(all.uses, kind)[0];
  const options = choices(all.providers, all.aliases, kind).sort((a, b) => Number(b.id === first) - Number(a.id === first));
  const model = options.some((o) => o.id === picked) ? picked : options[0]?.id ?? '';
  const writer = chatModel(all);
  const local = !!all.providers.find((p) => model.startsWith(`${p.id}/`))?.local;
  // A provider makes videos only from words here.
  const from = film && !local ? [] : chosen;
  const change = !film && from.length > 0;
  const choose = (next: string[]) => { setChosen(next); setShown(next.at(-1) ?? ''); setError(''); };
  const upload = async (files: File[]) => {
    try {
      const given: string[] = [];
      for (const f of files.filter(isPicture)) given.push(await api.keepMade('uploads', session, (await readFile(f)).split(',')[1] ?? ''));
      if (!given.length) return;
      await look();
      choose(film ? given.slice(-1) : given.slice(0, 10));
    } catch (e) { setError(api.errorText(e)); }
  };
  const run = async () => {
    const words = prompt.trim();
    if (!words || note || !model) return;
    const now = newJob();
    job.current = now;
    setError('');
    setNote('Getting ready…');
    try {
      setBefore(await api.doings().then((d) => d.at(-1)?.id ?? 0, () => 0));
      const improve = better && !!writer;
      const sources: string[] = [];
      for (const path of from) { const url = urlOf(path, await api.readMade(path)); sources.push(isFilm(path) ? await lastFrame(url) : url); }
      if (now.stopped) throw new Error(STOPPED);
      let done: { paths: string[]; facts: string; asked: string };
      if (film) {
        const start = sources.at(-1);
        const { width, height } = start ? await sizeOf(start) : { width: 0, height: 0 };
        setNote('Beginning the video…');
        const { paths: files, cost, asked } = await makeFilm(session, { model, prompt: words, improve, ...(start && { image: start, size: filmSize(model, width, height) }) }, now, (t) => setNote(`The video ${t}`));
        done = { paths: files, facts: [model, cost !== undefined && `cost $${cost}`].filter(Boolean).join(' · '), asked };
      } else {
        setNote(change ? 'Changing the picture…' : 'Making the picture…');
        const { paths: files, row, asked } = await makePictures(session, { model, prompt: words, improve, ...(await pickedLoras(model, change)), ...(change ? { images: sources.map((image_url) => ({ image_url })) } : { size }) }, change, now);
        done = { paths: files, facts: row ? [`${row.provider}/${row.model}`, seconds(row.total_ms), row.input !== null && `${count(row.input)} in / ${count(row.output)} out`, `cost ${money(row.cost_nano)}`].filter(Boolean).join(' · ') : '', asked };
      }
      setMade((before) => [...done.paths.map((path) => ({ path, facts: done.facts, asked: done.asked })), ...before]);
      setPrompt('');
      await look();
      const last = done.paths.at(-1)!;
      // The next words change this picture. A video starts from words again, unless one is chosen.
      if (film) setShown(last); else choose([last]);
    } catch (e) { if (!now.stopped) setError(api.errorText(e)); } finally { setNote(''); }
  };
  if (!options.length) return <div className="p-5"><Note side={<Button look="main" onClick={() => go('providers', kind)}>Add a provider</Button>}>No model for {SERVICE_LABELS[kind]} is on yet.</Note></div>;
  const about = made.find((m) => m.path === shown);
  const many = from.length > 1;
  const does = film ? (from.length ? (isFilm(from[0]!) ? 'The new video goes on from the end of this one.' : 'The video starts from the chosen picture.') : 'A new video, from your words.')
    : many ? `A picture out of the ${from.length} chosen ones.` : change ? 'Changes the chosen picture. For another one press New.' : 'A new picture, from your words.';
  return (
    <div className="grid h-full gap-4 overflow-auto p-5 min-[1000px]:grid-cols-[400px_minmax(0,1fr)]" onPaste={(e) => { const f = [...e.clipboardData.files]; if (f.length) void upload(f); }} onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); void upload([...e.dataTransfer.files]); }}>
      <Card className="flex min-h-0 flex-col">
        <form className="flex min-h-0 flex-1 flex-col gap-3" onSubmit={(e) => { e.preventDefault(); void run(); }}>
          <Field label="Model">{(id) => <ModelSelect id={id} label="Model" value={model} onChange={setPicked} options={options} />}</Field>
          <TextArea label="Prompt" placeholder={film ? 'What should happen in the video?' : change ? 'What should change in the picture?' : 'What should be in the picture?'} value={prompt} onChange={setPrompt} onEnter={() => void run()} />
          {!film && <LoraPick model={model} change={change} visible={visible} disabled={!!note} />}
          <div className="flex items-center gap-2" title={writer ? `${writer} corrects your words and writes them the way the model likes them.` : 'Choose a chat model first, under Models in use.'}>
            <Toggle label="Write my prompt better first" disabled={!writer} on={better && !!writer} onChange={(on) => { setBetter(on); localStorage.setItem('improve', on ? 'yes' : 'no'); }} />
            <span className="min-w-0 truncate">Write my prompt better first <span className="text-[13px] text-muted">{writer ? `with ${writer.slice(writer.lastIndexOf('/') + 1)}` : 'needs a chat model'}</span></span>
          </div>
          {!film && <Select aria-label="Size" disabled={change} value={change ? '' : size} onChange={(e) => setSize(e.target.value)}>{change && <option value="">As the chosen picture</option>}{SIZES.map(([id, name]) => <option key={id} value={id}>{name}, {id!.replace('x', ' × ')}</option>)}</Select>}
          <div className="flex gap-2">
            {note ? <Button className="flex-1" onClick={() => { job.current.stopped = true; job.current.stop(); setNote('Stopping…'); }}><Square size={13} fill="currentColor" aria-hidden />Stop</Button>
              : <Button look="main" type="submit" className="flex-1" disabled={!prompt.trim()}>{change ? (many ? 'Make it' : 'Change it') : 'Make it'}</Button>}
            <Copy label="Copy as code" text={asCurl(base, film ? '/videos' : change ? '/images/edits' : '/images/generations', { model, prompt: prompt || 'A fox in the snow', ...(better && !!writer && { improve: true }), ...(change ? { images: from.map(() => ({ image_url: 'data:image/png;base64,…' })) } : film ? from.length > 0 && { image: 'data:image/png;base64,…' } : { size }) })} />
          </div>
          <div className="border-t border-line pt-3"><b>Works on</b><p className={cx('text-[13px]', film && !local ? 'text-warn' : 'text-muted')}>{film && !local ? '! An online model makes videos only from words here, and one can cost a few dollars.' : does}</p></div>
          <Works className={cx('max-h-[420px] min-h-32 flex-1 grid-cols-4 pr-1', film && !local && 'pointer-events-none opacity-40')} paths={film ? paths : paths.filter((p) => !isFilm(p))} chosen={from} onChoose={choose} onFiles={(f) => void upload(f)} several={!film} />
        </form>
      </Card>
      <Card className="flex min-h-[420px] flex-col">
        <div className="flex min-h-0 flex-1 flex-col" aria-live="polite">
          {error && <div className="mb-3"><Note tone="bad">{error}</Note></div>}
          {note ? <div className="m-auto flex flex-col items-center gap-3 text-muted"><span className="size-7 animate-spin rounded-full border-2 border-accent border-t-transparent" aria-hidden /><p role="status">{note}</p>{steps.length > 0 && <ul aria-label="What the Hub does">{steps.slice(-4).map((s) => <Step key={s.id} step={s} />)}</ul>}</div>
            : shown ? <Shown path={shown} />
            : <div className="m-auto flex flex-col items-center gap-3 text-muted"><Icon size={34} strokeWidth={1.4} aria-hidden /><p>{film ? 'Your video comes here.' : 'Your picture comes here.'}</p></div>}
        </div>
        <div className="mt-3 flex min-h-9 items-end gap-3">
          <div className="min-w-0 flex-1 text-[13px] text-muted select-text">
            {!note && about?.asked && <details><summary className="cursor-pointer">The prompt it got</summary><p className="mt-1 text-ink">{about.asked}</p></details>}
            {!note && about && <p className="truncate">{about.facts}</p>}
          </div>
          <Button title="Open the folder with everything made here" onClick={() => void api.openMade(film ? 'videos' : 'images', null).catch((e) => setError(api.errorText(e)))}><FolderOpen size={15} aria-hidden />Folder</Button>
        </div>
      </Card>
    </div>
  );
}
