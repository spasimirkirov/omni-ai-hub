import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { nameOf, turn } from './agent.ts';
import type { Answer, Item, Reply, Result, Summary, Used } from './agent.ts';
import * as api from './api.ts';
import { chatReader } from './chat.ts';
import type { Call } from './chat.ts';
import type { Message } from './context.ts';
import { gigabytes } from './live.ts';
import { choices, count, inUse, moment, money, seconds } from './logic.ts';
import { PICTURE_ADVICE, PICTURE_TOOLS, usePictures } from './pictures.ts';
import { useHub } from './state.tsx';
import type { ChatEntry, Service } from './types.ts';
import { Button, Card, Confirm, cx, Field, Input, Modal, ModelSelect, Note, TextArea, Toggle } from './ui.tsx';

interface Chat { id: string; name: string; changed: number; model: string; pictures: boolean; items: Item[]; summary: Summary }
interface Asking { title: string; text: string; answer: (yes: boolean) => void }

const LABELS: Record<string, string> = { picture_models: 'Looked at the models for pictures', download_picture_model: 'Download of a model', make_picture: 'A picture' };
/** What a model that does not say is taken to read. */
const UNKNOWN_SIZE = 16_384;
const fresh = (): Chat => ({ id: moment(new Date()), name: '', changed: 0, model: '', pictures: true, items: [], summary: { count: 0, text: '' } });
const dataUrl = (b64: string) => `data:image/${b64.startsWith('/9j/') ? 'jpeg' : b64.startsWith('UklGR') ? 'webp' : 'png'};base64,${b64}`;

function readFile(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error('The file could not be read'));
    reader.readAsDataURL(file);
  });
}

/** A picture kept as a file; it may have been deleted since. */
function Made({ path }: { path: string }) {
  const [state, setState] = useState({ src: '', gone: false });
  useEffect(() => {
    let current = true;
    api.readMade(path).then((b64) => current && setState({ src: dataUrl(b64), gone: false }), () => current && setState({ src: '', gone: true }));
    return () => { current = false; };
  }, [path]);
  if (state.gone) return <p className="text-[13px] text-muted">This picture is not there any more: {path}</p>;
  return state.src ? <img src={state.src} alt="Made in this chat" title={path} className="my-2 max-h-[52vh] rounded-lg" /> : null;
}

function UsedTool({ call, note }: { call: Used; note: string }) {
  const { result } = call;
  return (
    <div className="my-1">
      <details className="text-[13px] text-muted">
        <summary className="cursor-pointer">{LABELS[call.name] ?? call.name} {result ? (result.failed ? <span className="text-warn">✗</span> : <span className="text-good">✓</span>) : note || '…'}</summary>
        <pre className="mt-1 max-h-48 overflow-auto rounded-lg bg-raised p-2 font-mono text-[12px] whitespace-pre-wrap select-text">{call.args || '{}'}{result && `\n\n${result.text}`}</pre>
      </details>
      {result?.made?.map((path) => <Made key={path} path={path} />)}
    </div>
  );
}

function Line({ item, writing, note }: { item: Item; writing: boolean; note: string }) {
  if (item.role === 'user') {
    return (
      <div className="ml-auto max-w-[85%] rounded-xl bg-accent-soft px-3 py-2">
        {(item.images ?? item.unseen)?.map((src, i) => <img key={i} src={src} alt="Attached" className="mb-1 max-h-40 rounded" />)}
        <p className="break-words whitespace-pre-wrap select-text">{item.text}</p>
      </div>
    );
  }
  return (
    <div className="max-w-full">
      {item.thinking && <details className="mb-1 text-[13px] text-muted"><summary className="cursor-pointer">Thinking</summary><p className="whitespace-pre-wrap select-text">{item.thinking}</p></details>}
      {(item.text || (writing && !item.calls)) && <p className="break-words whitespace-pre-wrap select-text">{item.text || '…'}</p>}
      {item.calls?.map((c, i) => <UsedTool key={i} call={c} note={writing ? note : 'stopped'} />)}
      {item.error && <Note tone="bad">{item.error}</Note>}
      {item.facts && !item.calls && <p className="mt-1 text-[13px] text-muted">{item.facts}</p>}
    </div>
  );
}

function Rename({ entry, onDone }: { entry: ChatEntry; onDone: (name: string | null) => void }) {
  const [name, setName] = useState(entry.name);
  return (
    <Modal title="Rename the chat" onClose={() => onDone(null)}>
      <form onSubmit={(e) => { e.preventDefault(); if (name.trim()) onDone(name.trim().slice(0, 100)); }}>
        <Field label="Name">{(id) => <Input id={id} autoFocus value={name} onChange={(e) => setName(e.target.value)} />}</Field>
        <div className="mt-4 flex justify-end gap-2"><Button onClick={() => onDone(null)}>Cancel</Button><Button look="main" type="submit" disabled={!name.trim()}>Rename</Button></div>
      </form>
    </Modal>
  );
}

/** Chats that are kept, with tools. Each one is a session of its own. */
export default function ChatRoom({ compare }: { compare: ReactNode }) {
  const { all, reload } = useHub();
  const [list, setList] = useState<ChatEntry[]>([]);
  const [chat, setChat] = useState<Chat>(fresh);
  const [text, setText] = useState('');
  const [images, setImages] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [note, setNote] = useState('');
  const [asking, setAsking] = useState<Asking | null>(null);
  const [dialog, setDialog] = useState<{ kind: 'rename' | 'delete'; entry: ChatEntry } | null>(null);
  const work = useRef({ stopped: false, stop: () => {} });
  const file = useRef<HTMLInputElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const refresh = useCallback(() => api.chats().then(setList, (e) => setError(api.errorText(e))), []);
  useEffect(() => { void refresh(); }, [refresh]);
  const last = chat.items.at(-1);
  useEffect(() => { end.current?.scrollIntoView({ block: 'nearest' }); }, [chat.items.length, last?.text, asking, note]);

  const first = inUse(all.uses, 'chat')[0];
  const options = choices(all.providers, all.aliases, 'chat').sort((a, b) => Number(b.id === first) - Number(a.id === first));
  const model = options.some((o) => o.id === chat.model) ? chat.model : options[0]?.id ?? '';
  const can = (s: Service) => !!options.find((o) => o.id === model)?.services.includes(s);

  const keep = async (c: Chat) => { try { await api.saveChat(c.id, c); await refresh(); } catch (e) { setError(api.errorText(e)); } };
  const open = async (id: string) => {
    setError('');
    try { setChat({ ...fresh(), ...(await api.readChat<Chat>(id)), id }); } catch (e) { setError(api.errorText(e)); void refresh(); }
  };

  /** One request to a model; `work.stop` ends it. */
  const request = async (body: object, onText: (text: string) => void): Promise<Reply & { text: string }> => {
    let status = 0;
    let raw = '';
    let facts = '';
    const playing = api.play({ path: '/chat/completions', json: { model, ...body } }, (e) => {
      if (e.event === 'start') status = e.status;
      else if (e.event === 'text') { raw += e.text; if (status < 300) onText(e.text); }
      else if (e.event === 'end' && e.row) {
        const r = e.row;
        facts = [`${r.provider}/${r.model}`, seconds(r.total_ms), r.input !== null && `${count(r.input)} in / ${count(r.output)} out`, `cost ${money(r.cost_nano)}`].filter(Boolean).join(' · ');
      }
    });
    work.current.stop = playing.stop;
    await playing.done;
    return { status, raw: status >= 300 ? api.problemIn(raw) || raw || `HTTP ${status}` : '', facts, text: raw };
  };
  const allow = (title: string, about: string) => new Promise<boolean>((resolve) => {
    const answer = (yes: boolean) => { setAsking(null); work.current.stop = () => {}; resolve(yes); };
    work.current.stop = () => answer(false);
    setAsking({ title, text: about, answer });
  });
  const download = async (id: string) => {
    work.current.stop = () => void api.comfyCancel(id);
    const timer = setInterval(() => {
      api.comfyView().then((v) => { const job = v.jobs.find((j) => j.id === id); if (job) setNote(`${gigabytes(job.done)} of ${gigabytes(job.size)}`); }, () => {});
    }, 1500);
    try {
      const name = await api.comfyGet(id);
      await reload();
      return `${(await api.load()).providers.find((p) => p.preset === 'comfyui')?.id ?? 'comfyui'}/${name}`;
    } catch (e) { throw new Error(e === 'Stopped.' ? 'The user stopped the download.' : api.errorText(e)); } finally { clearInterval(timer); setNote(''); }
  };
  const make = async (session: string, body: Record<string, unknown>, change: boolean) => {
    let raw = '';
    let status = 0;
    const playing = api.play({ path: change ? '/images/edits' : '/images/generations', json: body }, (e) => { if (e.event === 'start') status = e.status; else if (e.event === 'text') raw += e.text; });
    work.current.stop = playing.stop;
    setNote('is being made…');
    try { await playing.done; } finally { setNote(''); }
    if (work.current.stopped) throw new Error('The user stopped this.');
    if (status >= 300 || !status) throw new Error(api.problemIn(raw) || `The picture was not made (${status}).`);
    const paths: string[] = [];
    for (const d of (JSON.parse(raw) as { data: { b64_json: string }[] }).data) paths.push(await api.keepMade('images', session, d.b64_json));
    return paths;
  };

  const send = async () => {
    if (!text.trim() || busy || !model) return;
    const started: Chat = { ...chat, model, name: chat.name || nameOf(text), items: [...chat.items, { role: 'user', text: text.trim(), ...(images.length > 0 && { [can('vision') ? 'images' : 'unseen']: images }) }] };
    // A model that cannot see still may change the picture with a tool.
    const attached = images;
    let now = started;
    const put = (c: Chat) => { now = { ...c, changed: Date.now() }; setChat(now); };
    work.current = { stopped: false, stop: () => {} };
    put(started);
    setText('');
    setImages([]);
    setError('');
    setBusy(true);
    await keep(now);
    const made = () => now.items.flatMap((i) => (i.role === 'assistant' ? i.calls ?? [] : [])).flatMap((c) => c.result?.made ?? []);
    const use = async (call: Call, input: Record<string, unknown>): Promise<Result> => usePictures(call.name, input, {
      view: api.comfyView, allow, get: download, make: (body, change) => make(now.id, body, change),
      ready: async () => {
        const { providers, aliases, uses } = await api.load();
        const chosen = inUse(uses, 'images')[0];
        const local = (id: string) => !!providers.find((p) => id.startsWith(`${p.id}/`))?.local;
        return choices(providers, aliases, 'images').sort((a, b) => Number(b.id === chosen) - Number(a.id === chosen)).map((m) => ({ id: m.id, local: local(m.id) }));
      },
      attached: () => now.items.flatMap((i) => (i.role === 'user' && (i.images ?? i.unseen) ? [(i.images ?? i.unseen)!] : [])).at(-1) ?? [],
      last: async () => { const path = made().at(-1); return path ? [dataUrl(await api.readMade(path))] : []; },
    });
    try {
      const limit = (await api.contextSize(model).catch(() => null)) ?? UNKNOWN_SIZE;
      const about = attached.length && !can('vision') ? ' The user attached a picture. You cannot see it, but make_picture can change it.' : '';
      await turn({
        items: started.items, summary: started.summary, sizes: { limit, reserve: 4096 }, tools: started.pictures ? PICTURE_TOOLS : [], use,
        system: `You are a helpful assistant in Omni AI Hub, a program on the computer of the user. Answer in the language of the user. Today is ${new Date().toISOString().slice(0, 10)}.${started.pictures ? ` ${PICTURE_ADVICE}${about}` : ''}`,
        ask: (messages, tools, onChunk) => request({ messages, stream: true, ...(tools.length && { tools }) }, chatReader(onChunk)),
        sumUp: async (messages: Message[]) => {
          setNote('summing up the older part…');
          const said = await request({ messages }, () => {}).catch(() => null);
          setNote('');
          try { return said && said.status < 300 ? String((JSON.parse(said.text) as { choices: { message: { content: string } }[] }).choices[0]!.message.content) : ''; } catch { return ''; }
        },
        onChange: (items, summary) => put({ ...now, items, summary }), stopped: () => work.current.stopped,
      });
    } catch (e) {
      const problem = api.errorText(e);
      put({ ...now, items: now.items.at(-1)?.role === 'assistant' ? [...now.items.slice(0, -1), { ...(now.items.at(-1) as Answer), error: problem }] : [...now.items, { role: 'assistant', text: '', error: problem }] });
    }
    setBusy(false);
    setNote('');
    setAsking(null);
    await keep(now);
  };
  const stop = () => { work.current.stopped = true; work.current.stop(); };
  const attach = (files: Iterable<File>) => {
    for (const f of files) if (/^image\/(png|jpeg|webp)$/.test(f.type)) void readFile(f).then((url) => setImages((have) => [...have, url].slice(0, 6)), (e) => setError(api.errorText(e)));
  };

  const [two, setTwo] = useState(false);
  if (two) return <><div><Button onClick={() => setTwo(false)}>Back to the chats</Button></div>{compare}</>;
  return (
    <div className="grid grid-cols-[210px_1fr] items-start gap-3">
      <Card>
        <Button look="main" className="mb-2 w-full" disabled={busy} onClick={() => { setChat(fresh()); setText(''); setImages([]); setError(''); }}>New chat</Button>
        <ul aria-label="Chats" className="max-h-[60vh] overflow-auto">
          {list.map((c) => (
            <li key={c.id} className="group flex items-center">
              <button type="button" disabled={busy} aria-current={c.id === chat.id} title={c.name} onClick={() => void open(c.id)}
                className={cx('min-w-0 flex-1 truncate rounded-lg px-2 py-1.5 text-left', c.id === chat.id ? 'bg-accent-soft font-semibold text-accent' : 'hover:bg-raised')}>{c.name || 'New chat'}</button>
              <Button look="quiet" className="!px-1 !py-0" disabled={busy} aria-label={`Rename ${c.name}`} title="Rename" onClick={() => setDialog({ kind: 'rename', entry: c })}>✎</Button>
              <Button look="quiet" className="!px-1 !py-0" disabled={busy} aria-label={`Delete ${c.name}`} title="Delete" onClick={() => setDialog({ kind: 'delete', entry: c })}>✕</Button>
            </li>
          ))}
        </ul>
        {!list.length && <p className="text-[13px] text-muted">Your chats are kept here, on this computer.</p>}
      </Card>
      <div className="flex min-w-0 flex-col gap-3">
        <Card title={<ModelSelect label="Model" value={model} onChange={(id) => setChat({ ...chat, model: id })} options={options} />}
          side={<><span className="text-[13px] text-muted" title="The model may make pictures, and ask you to download models for ComfyUI">Pictures</span><Toggle label="Pictures" on={chat.pictures} onChange={(pictures) => setChat({ ...chat, pictures })} /></>}>
          <div className="flex max-h-[56vh] min-h-40 flex-col gap-3 overflow-auto" aria-live="polite">
            {!chat.items.length && <p className="m-auto max-w-md text-center text-muted">Ask something, or say what you want to see. When a model for it is missing, the chat finds one and asks before it downloads.</p>}
            {chat.items.map((item, i) => <Line key={i} item={item} writing={busy && i === chat.items.length - 1} note={note} />)}
            {asking && (
              <div role="alertdialog" aria-label={asking.title} className="rounded-xl border border-accent p-3">
                <b>{asking.title}</b><p className="mt-1 mb-3 text-muted">{asking.text}</p>
                <div className="flex gap-2"><Button look="main" onClick={() => asking.answer(true)}>Yes</Button><Button onClick={() => asking.answer(false)}>No</Button></div>
              </div>
            )}
            <div ref={end} />
          </div>
        </Card>
        <Card>
          <div onPaste={(e) => attach(e.clipboardData.files)} onDragOver={(e) => e.preventDefault()} onDrop={(e) => { e.preventDefault(); attach(e.dataTransfer.files); }}>
            <TextArea label="Message" placeholder="Enter sends, Shift+Enter makes a new line. Pictures can be pasted or dropped here." value={text} onChange={setText} onEnter={() => void send()} />
          </div>
          {images.length > 0 && <div className="mt-2 flex gap-2">{images.map((src, i) => <button key={i} type="button" title="Remove" aria-label={`Remove picture ${i + 1}`} onClick={() => setImages(images.filter((_, n) => n !== i))}><img src={src} alt="" className="h-14 rounded" /></button>)}</div>}
          {error && <Note tone="bad">{error}</Note>}
          <div className="mt-2 flex flex-wrap items-center gap-2">
            <input ref={file} type="file" multiple accept="image/png,image/jpeg,image/webp" hidden onChange={(e) => { attach([...(e.target.files ?? [])]); e.target.value = ''; }} />
            <Button onClick={() => file.current?.click()}>Add a picture</Button>
            <Button disabled={busy} onClick={() => setTwo(true)}>Compare two</Button>
            <Button onClick={() => void api.openMade('images', chat.id).catch((e) => setError(api.errorText(e)))}>Open Generated Images</Button>
            {note && <span role="status" className="text-[13px] text-muted">{note}</span>}
            <span className="flex-1" />
            {busy ? <Button onClick={stop}>Stop</Button> : <Button look="main" disabled={!text.trim() || !model} onClick={() => void send()}>Send</Button>}
          </div>
        </Card>
      </div>
      {dialog?.kind === 'rename' && <Rename entry={dialog.entry} onDone={(name) => {
        const { id } = dialog.entry;
        setDialog(null);
        if (!name) return;
        if (id === chat.id) setChat({ ...chat, name });
        void api.readChat<Chat>(id).then((c) => keep({ ...c, name }), (e) => setError(api.errorText(e)));
      }} />}
      {dialog?.kind === 'delete' && <Confirm title={`Delete “${dialog.entry.name}”?`} text="The chat is deleted from this computer. The pictures made in it stay in their folder." action="Delete" onClose={() => setDialog(null)}
        onConfirm={async () => { await api.deleteChat(dialog.entry.id); if (dialog.entry.id === chat.id) setChat(fresh()); setDialog(null); await refresh(); }} />}
    </div>
  );
}
