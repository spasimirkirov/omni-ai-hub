import { useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import * as api from '../api.ts';
import { chatReader } from '../chat.ts';
import ChatRoom from '../ChatRoom.tsx';
import { choices, count, inUse, money, seconds, SERVICE_LABELS } from '../logic.ts';
import { readFile } from '../files.ts';
import { asCurl } from '../snippets.ts';
import { ABILITY_ICONS } from '../icons.tsx';
import { useHub } from '../state.tsx';
import Studio from '../Studio.tsx';
import { useStudio } from '../studioSessions.ts';
import { Microphone, VoiceSelect } from '../Voice.tsx';
import { Words } from '../Words.tsx';
import { useWorks } from '../Works.tsx';
import type { Row, Service } from '../types.ts';
import { Button, Card, Copy, Field, Input, ModelSelect, Note, Select, Tabs, TextArea } from '../ui.tsx';

type Kind = Exclude<Service, 'reasoning'>;
const KINDS: Kind[] = ['chat', 'vision', 'images', 'video', 'tts', 'stt', 'decision', 'embeddings', 'rerank'];
/** What another page asked to try. */
export type Wanted = { kind: Service; preset?: string } | null;

/** The models to choose from, the one in use first. */
function useOptions(service: Service, as: Service = service) {
  const { all } = useHub();
  const chosen = inUse(all.uses, as)[0];
  const options = choices(all.providers, all.aliases, service);
  return options.sort((a, b) => Number(b.id === chosen) - Number(a.id === chosen));
}

function Facts({ row, model }: { row: Row | null; model?: string }) {
  if (!row) return null;
  return (
    <p className="mt-2 text-[13px] text-muted">
      {[model || `${row.provider}/${row.model}`, seconds(row.total_ms), row.first_ms !== null && `first word ${seconds(row.first_ms)}`,
        row.input !== null && `${count(row.input)} in / ${count(row.output)} out`, `cost ${money(row.cost_nano)}`, row.attempts > 1 && `${row.attempts} models tried`].filter(Boolean).join(' · ')}
    </p>
  );
}

interface Turn { role: 'user' | 'assistant'; text: string; thinking?: string; image?: string; error?: string; row?: Row | null }

function useChat(model: string, effort: string) {
  const [turns, setTurns] = useState<Turn[]>([]);
  const [busy, setBusy] = useState(false);
  const stop = useRef<() => void>(() => {});
  const send = async (text: string, image: string) => {
    const before = turns.filter((t) => !t.error && (t.text || t.role === 'user'));
    const asked: Turn = { role: 'user', text, ...(image && { image }) };
    setTurns([...before, asked, { role: 'assistant', text: '' }]);
    setBusy(true);
    const change = (f: (t: Turn) => Turn) => setTurns((all) => all.map((t, i) => (i === all.length - 1 ? f(t) : t)));
    const messages = [...before, asked].map((t) => ({
      role: t.role, content: t.image ? [{ type: 'text', text: t.text }, { type: 'image_url', image_url: { url: t.image } }] : t.text,
    }));
    let status = 0;
    let raw = '';
    const read = chatReader((c) => change((t) => ({ ...t, text: t.text + c.text, thinking: (t.thinking ?? '') + c.thinking })));
    const playing = api.play({ path: '/chat/completions', json: { model, messages, stream: true, ...(effort && { reasoning_effort: effort }) } }, (e) => {
      if (e.event === 'start') status = e.status;
      else if (e.event === 'text') { if (status < 300) read(e.text); else raw += e.text; }
      else if (e.event === 'end') change((t) => ({ ...t, row: e.row, ...(status >= 300 && { error: api.problemIn(raw) || `HTTP ${status}` }) }));
    });
    stop.current = playing.stop;
    await playing.done.catch((e) => change((t) => ({ ...t, error: api.errorText(e) })));
    setBusy(false);
  };
  return { turns, busy, send, stop: () => stop.current(), clear: () => setTurns([]) };
}

function Talk({ turns }: { turns: Turn[] }) {
  const end = useRef<HTMLDivElement>(null);
  const last = turns.at(-1);
  useEffect(() => { end.current?.scrollIntoView({ block: 'nearest' }); }, [turns.length, last?.text, last?.error]);
  return (
    <div className="flex max-h-[48vh] min-h-32 flex-col gap-3 overflow-auto" aria-live="polite">
      {!turns.length && <p className="m-auto text-muted">Nothing here is saved. It is gone when you close the app.</p>}
      {turns.map((t, i) => (
        <div key={i} className={t.role === 'user' ? 'ml-auto max-w-[85%] rounded-xl bg-accent-soft px-3 py-2' : 'max-w-full'}>
          {t.image && <img src={t.image} alt="Attached" className="mb-1 max-h-32 rounded" />}
          {t.thinking && <details className="mb-1 text-[13px] text-muted"><summary className="cursor-pointer">Thinking</summary><p className="whitespace-pre-wrap">{t.thinking}</p></details>}
          {t.role === 'assistant' && t.text ? <Words text={t.text} /> : <p className="break-words whitespace-pre-wrap select-text">{t.text || (t.role === 'assistant' && !t.error && !t.row ? '…' : '')}</p>}
          {t.error && <Note tone="bad">{t.error}</Note>}
          {t.row && !t.error && <Facts row={t.row} />}
        </div>
      ))}
      <div ref={end} />
    </div>
  );
}

function Chat({ as = 'chat', both = false }: { as?: 'chat' | 'vision' | 'decision'; both?: boolean }) {
  const { base } = useHub();
  const options = useOptions(as === 'vision' ? 'vision' : 'chat', as);
  const [models, setModels] = useState<[string, string]>(['', '']);
  const [two, setTwo] = useState(both);
  const [effort, setEffort] = useState('');
  const [text, setText] = useState('');
  const [image, setImage] = useState('');
  const [error, setError] = useState('');
  // A model picked here may be gone by now.
  const [one, other] = models.map((id) => (options.some((o) => o.id === id) ? id : ''));
  const first = one || options[0]?.id || '';
  const second = other || options[1]?.id || first;
  const active = two ? [first, second] : [first];
  const can = (s: Service) => active.every((id) => options.find((o) => o.id === id)?.services.includes(s));
  const thinking = can('reasoning') ? effort : '';
  const a = useChat(first, thinking);
  const b = useChat(second, thinking);
  const busy = a.busy || b.busy;
  const send = () => {
    if (!text.trim() || busy || !first) return;
    const picture = can('vision') ? image : '';
    void a.send(text, picture);
    if (two) void b.send(text, picture);
    setText('');
    setImage('');
  };
  const pick = (i: 0 | 1, id: string) => setModels(i ? [models[0], id] : [id, models[1]]);
  if (!options.length) return <None kind={as} />;
  return (
    <>
      {as === 'vision' && !image && !a.turns.length && <Note>Add a picture, then ask about it.</Note>}
      <div className={two ? 'grid grid-cols-2 gap-3' : ''}>
        <Card title={<ModelSelect label="Model" value={first} onChange={(id) => pick(0, id)} options={options} />}><Talk turns={a.turns} /></Card>
        {two && <Card title={<ModelSelect label="Second model" value={second} onChange={(id) => pick(1, id)} options={options} />}><Talk turns={b.turns} /></Card>}
      </div>
      <Card>
        <TextArea label="Message" placeholder="Ask something. Enter sends, Shift+Enter makes a new line." value={text} onChange={setText} onEnter={send} />
        {image && <div className="mt-2 flex items-center gap-2"><img src={image} alt="To send" className="h-14 rounded" /><Button look="quiet" onClick={() => setImage('')}>Remove</Button></div>}
        {error && <Note tone="bad">{error}</Note>}
        <div className="mt-2 flex flex-wrap items-center gap-2">
          {can('vision') && <Pick label="Add a picture" accept="image/*" onFile={(f) => void readFile(f).then(setImage, (e) => setError(api.errorText(e)))} />}
          {can('reasoning') && (
            <Select aria-label="Thinking" className="!w-44" value={effort} onChange={(e) => setEffort(e.target.value)}>
              <option value="">Thinking: usual</option><option value="low">Thinking: low</option><option value="medium">Thinking: medium</option><option value="high">Thinking: high</option>
            </Select>
          )}
          <Button onClick={() => setTwo(!two)} aria-pressed={two}>{two ? 'One model' : 'Compare two'}</Button>
          <Copy label="Copy as code" text={asCurl(base, '/chat/completions', { model: first, messages: [{ role: 'user', content: text || 'Hello!' }], ...(thinking && { reasoning_effort: thinking }) })} />
          <span className="flex-1" />
          {(a.turns.length > 0 || b.turns.length > 0) && !busy && <Button look="quiet" onClick={() => { a.clear(); b.clear(); }}>Start over</Button>}
          {busy ? <Button onClick={() => { a.stop(); b.stop(); }}>Stop</Button> : <Button look="main" disabled={!text.trim()} onClick={send}>Send</Button>}
        </div>
      </Card>
    </>
  );
}

function Pick({ label, accept, onFile }: { label: string; accept: string; onFile: (f: File) => void }) {
  const ref = useRef<HTMLInputElement>(null);
  return (
    <>
      <input ref={ref} type="file" accept={accept} hidden onChange={(e) => { const f = e.target.files?.[0]; if (f) onFile(f); e.target.value = ''; }} />
      <Button onClick={() => ref.current?.click()}>{label}</Button>
    </>
  );
}

function None({ kind }: { kind: Service }) {
  const { go } = useHub();
  return <Note side={<Button look="main" onClick={() => go('providers', kind)}>Add a provider</Button>}>No model for {SERVICE_LABELS[kind]} is on yet.</Note>;
}

/** One question, one answer: every kind but chat. */
function Single({ kind, path, body, ready, fields, show, audio }: {
  kind: Service; path: string; body: (model: string) => unknown; ready: boolean; fields: (model: string) => ReactNode;
  show: (answer: api.PlayAnswer) => ReactNode; audio?: { base64: string; type: string } | null;
}) {
  const { base } = useHub();
  const Icon = ABILITY_ICONS[kind];
  const options = useOptions(kind);
  const [picked, setPicked] = useState('');
  const [state, setState] = useState<{ busy: boolean; error: string; shown: ReactNode }>({ busy: false, error: '', shown: null });
  const model = options.some((o) => o.id === picked) ? picked : options[0]?.id || '';
  if (!options.length) return <None kind={kind} />;
  const run = async () => {
    setState({ busy: true, error: '', shown: null });
    try {
      const request = audio ? { path: `${path}?model=${encodeURIComponent(model)}`, audio: audio.base64, contentType: audio.type } : { path, json: body(model) };
      const answer = await api.ask(request);
      let shown: ReactNode;
      // Some servers answer 200 with an error, or with something else than was asked for.
      try { shown = show(answer); } catch { throw new Error(api.problemIn(answer.text) || 'The model answered with something this page cannot show.'); }
      setState({ busy: false, error: '', shown: <>{shown}<Facts row={answer.row} model={answer.model} /></> });
    } catch (e) { setState({ busy: false, error: api.errorText(e), shown: null }); }
  };
  return (
    <div className="grid items-start gap-4 min-[1000px]:grid-cols-[400px_minmax(0,1fr)]">
    <Card>
      <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); if (ready && !state.busy) void run(); }}>
        <Field label="Model">{(id) => <ModelSelect id={id} label="Model" value={model} onChange={setPicked} options={options} />}</Field>
        {fields(model)}
        <div className="flex gap-2"><Button look="main" type="submit" className="flex-1" busy={state.busy} disabled={!ready}>Run</Button>{!audio && kind !== 'stt' && <Copy label="Copy as code" text={asCurl(base, path, body(model))} />}</div>
      </form>
    </Card>
    <Card title="Answer" className="flex min-h-[calc(100vh-150px)] flex-col">
      <div aria-live="polite" className={state.shown || state.error ? '' : 'm-auto text-center'}>
        {state.error && <Note tone="bad">{state.error}</Note>}
        {state.shown ?? (!state.error && (
          <div className="flex flex-col items-center gap-3 pb-16 text-muted">
            {state.busy ? <span className="size-7 animate-spin rounded-full border-2 border-accent border-t-transparent" aria-hidden /> : <Icon size={34} strokeWidth={1.4} aria-hidden />}
            <p>{state.busy ? 'Working on it…' : 'The answer comes here.'}</p>
          </div>
        ))}
      </div>
    </Card>
    </div>
  );
}

const parsed = <T,>(a: api.PlayAnswer): T => JSON.parse(a.text) as T;

function Speech() {
  const [text, setText] = useState('');
  const [voice, setVoice] = useState('');
  return <Single kind="tts" path="/audio/speech" ready={!!text.trim()} body={(model) => ({ model, input: text, ...(voice && { voice }) })}
    fields={(model) => <><VoiceSelect model={model} value={voice} onChange={setVoice} /><TextArea label="Text" placeholder="What should it say?" value={text} onChange={setText} /></>}
    show={(a) => <audio controls autoPlay src={`data:${a.contentType};base64,${a.base64}`} />} />;
}

function Hearing() {
  const [file, setFile] = useState<{ name: string; base64: string; type: string } | null>(null);
  const [error, setError] = useState('');
  const take = (f: File) => {
    if (f.size > 25 * 1024 * 1024) return setError('The recording is too long (25 MB at most)');
    setError('');
    void readFile(f).then((url) => setFile({ name: f.name, base64: url.split(',')[1] ?? '', type: f.type || 'audio/wav' }), (e) => setError(api.errorText(e)));
  };
  return <Single kind="stt" path="/audio/transcriptions" ready={!!file} body={() => null} audio={file}
    fields={() => <div className="flex items-center gap-3"><Microphone onDone={take} onError={setError} /><Pick label="Choose a recording" accept="audio/*" onFile={take} /><span className="text-muted">{file?.name}</span>{error && <span className="text-bad">{error}</span>}</div>}
    show={(a) => <p className="whitespace-pre-wrap select-text">{parsed<{ text: string }>(a).text}</p>} />;
}

function Embeddings() {
  const [text, setText] = useState('a cat\na kitten\na train');
  const lines = text.split('\n').map((l) => l.trim()).filter(Boolean);
  return <Single kind="embeddings" path="/embeddings" ready={lines.length > 0} body={(model) => ({ model, input: lines })}
    fields={() => <TextArea label="Texts" value={text} onChange={setText} placeholder="One text a line" rows={4} />}
    show={(a) => {
      const vectors = parsed<{ data: { embedding: number[] }[] }>(a).data.map((d) => d.embedding);
      const dot = (x: number[], y: number[]) => x.reduce((n, v, i) => n + v * (y[i] ?? 0), 0);
      const near = (y: number[]) => dot(vectors[0]!, y) / Math.sqrt(dot(vectors[0]!, vectors[0]!) * dot(y, y));
      return <><p className="mb-1 text-muted">{vectors[0]?.length} numbers for each text. How close each one is to the first:</p>
        <ol>{vectors.map((v, i) => <li key={i} className="flex justify-between border-t border-line py-1"><span>{lines[i]}</span><span className="tabular-nums">{near(v).toFixed(3)}</span></li>)}</ol></>;
    }} />;
}

function Rerank() {
  const [query, setQuery] = useState('How do I reset my password?');
  const [text, setText] = useState('Opening hours are 9 to 5.\nClick “Forgot password” on the sign-in page.\nWe ship worldwide.');
  const documents = text.split('\n').map((l) => l.trim()).filter(Boolean);
  return <Single kind="rerank" path="/rerank" ready={!!query.trim() && documents.length > 0} body={(model) => ({ model, query, documents })}
    fields={() => <><Field label="Question">{(id) => <Input id={id} value={query} onChange={(e) => setQuery(e.target.value)} />}</Field><TextArea label="Documents" placeholder="One document a line" value={text} onChange={setText} rows={4} /></>}
    show={(a) => <ol>{parsed<{ results: { index: number; relevance_score: number }[] }>(a).results.map((r) => <li key={r.index} className="flex justify-between gap-3 border-t border-line py-1"><span>{documents[r.index]}</span><span className="tabular-nums">{r.relevance_score.toFixed(3)}</span></li>)}</ol>} />;
}

const QUESTIONS = '{\n  "tone": {\n    "type": "choice",\n    "instructions": "What is the tone of this message?",\n    "criteria": { "angry": "Upset or hostile", "calm": "Neutral or polite" }\n  }\n}';
function Questions() {
  const [state, setState] = useState('I was charged twice this month. Please refund the extra charge.');
  const [questions, setQuestions] = useState(QUESTIONS);
  let read: unknown = null;
  try { read = JSON.parse(questions); } catch { /* shown below */ }
  return <Single kind="decision" path="/decisions" ready={!!state.trim() && !!read} body={(model) => ({ model, state, questions: read })}
    fields={() => <><TextArea label="Text" value={state} onChange={setState} /><TextArea label="Questions" mono value={questions} onChange={setQuestions} rows={8} />{!read && <p className="text-bad">The questions are not valid JSON.</p>}</>}
    show={(a) => <pre className="overflow-hidden rounded-lg bg-raised p-3 font-mono text-[13px] break-words whitespace-pre-wrap select-text">{JSON.stringify(parsed<{ answers?: unknown }>(a).answers ?? parsed<unknown>(a), null, 2)}</pre>} />;
}

/** A decision model answers questions; a chat model that decides is simply asked. */
function Decision() {
  const { all } = useHub();
  const chosen = inUse(all.uses, 'decision')[0];
  const real = choices(all.providers, all.aliases, 'decision');
  return real.length && (!chosen || real.some((o) => o.id === chosen)) ? <Questions /> : <Chat as="decision" />;
}

const PANELS: Record<Exclude<Kind, 'chat' | 'images' | 'video'>, () => ReactNode> = { vision: () => <Chat as="vision" />, tts: Speech, stt: Hearing, embeddings: Embeddings, rerank: Rerank, decision: Decision };

function Talks({ visible, paths, look }: { visible: boolean; paths: string[]; look: () => Promise<void> }) {
  const { all } = useHub();
  return choices(all.providers, all.aliases, 'chat').length ? <ChatRoom visible={visible} paths={paths} look={look} compare={<Chat both />} /> : <div className="p-5"><None kind="chat" /></div>;
}

export default function Playground({ wanted, visible }: { wanted: Wanted; visible: boolean }) {
  const [kind, setKind] = useState<Kind>('chat');
  useEffect(() => { if (wanted && wanted.kind !== 'reasoning') setKind(wanted.kind); }, [wanted]);
  const Panel = kind === 'chat' || kind === 'images' || kind === 'video' ? null : PANELS[kind];
  const { paths, look } = useWorks(visible);
  const studio = useStudio(visible);
  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center gap-x-6 gap-y-2 border-b border-line px-5 py-3">
        <h1 className="text-[17px] font-semibold">Playground</h1>
        <Tabs label="Kind of model" tabs={KINDS.map((k) => [k, SERVICE_LABELS[k], ABILITY_ICONS[k]])} value={kind} onChange={setKind} />
      </header>
      {/* Stays alive: an answer or a download goes on while you look at another tab. */}
      <div hidden={kind !== 'chat'} className="min-h-0 flex-1"><Talks visible={visible && kind === 'chat'} paths={paths} look={look} /></div>
      {(['images', 'video'] as const).map((k) => <div key={k} hidden={kind !== k} className="min-h-0 flex-1"><Studio film={k === 'video'} visible={visible && kind === k} studio={studio} /></div>)}
      {Panel && <div className="rolls flex min-h-0 flex-1 flex-col gap-4 overflow-auto p-5"><Panel key={kind} /></div>}
    </div>
  );
}
