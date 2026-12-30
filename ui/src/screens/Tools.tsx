import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from '../api.ts';
import { gigabytes } from '../live.ts';
import type { ToolDraft, ToolOffer, ToolServer, ToolsView } from '../types.ts';
import { Button, Card, Confirm, Field, Input, Link, Modal, Note, Screen, TextArea, Toggle } from '../ui.tsx';

const runs = (o: ToolOffer) => o.url || [o.program, ...o.args].join(' ');

function State({ server }: { server: ToolServer }) {
  const { state, got, size } = server.status;
  if (!server.on) return <span className="text-muted">Off</span>;
  if (state === 'downloading') return <span className="text-accent">Downloading{size ? ` ${gigabytes(got)} of ${gigabytes(size)}` : '…'}</span>;
  if (state === 'starting') return <span className="text-accent">Starting…</span>;
  if (state === 'ready') return <span className="text-good">● Ready</span>;
  if (state === 'sign_in') return <span className="text-warn">Sign in first</span>;
  if (state === 'failed') return <span className="text-bad">Did not start</span>;
  return <span className="text-muted">Starts when it is used</span>;
}

function Server({ server, act, signing, onSignIn, onStart, onRemove }:
  { server: ToolServer; act: (job: () => Promise<unknown>) => void; signing: boolean; onSignIn: () => void; onStart: () => void; onRemove: () => void }) {
  const { state, problem } = server.status;
  const busy = state === 'downloading' || state === 'starting';
  return (
    <li className="border-t border-line py-3 first:border-0">
      <div className="flex items-center gap-3">
        <span className="min-w-0 flex-1"><b>{server.name}</b><span className="block truncate font-mono text-[12px] text-muted" title={server.runs}>{server.runs}</span></span>
        <span className="text-[13px]"><State server={server} /></span>
        {signing ? <Button onClick={() => void api.cancelSignIn()}>Cancel the sign-in</Button>
          : server.on && (state === 'sign_in' ? <Button look="main" onClick={onSignIn}>Sign in</Button>
            : state === 'ready' ? <Button onClick={() => act(() => api.toolsStop(server.id))}>Stop</Button>
              : <Button busy={busy} onClick={onStart}>{state === 'failed' ? 'Try again' : 'Start'}</Button>)}
        <Button look="quiet" aria-label={`Remove ${server.name}`} onClick={onRemove}>Remove</Button>
        <Toggle label={server.name} on={server.on} onChange={(on) => act(() => api.toolsSwitch(server.id, on))} />
      </div>
      {problem && <div className="mt-2"><Note tone="bad"><span className="whitespace-pre-wrap select-text">{problem}</span></Note></div>}
      {server.tools.length > 0 && (
        <details className="mt-2">
          <summary className="cursor-pointer text-[13px] text-muted">What it can do ({server.tools.length})</summary>
          <ul className="mt-1 max-h-80 overflow-auto">
            {server.tools.map((t) => (
              <li key={t.name} className="flex items-center gap-3 border-t border-line py-1.5 text-[13px]">
                <span className="min-w-0 flex-1"><b>{t.title || t.name}</b><span className="line-clamp-2 text-muted" title={t.about}>{t.about}</span></span>
                {t.changed && <span className="text-warn">Changed: asks again</span>}
                <label className="flex items-center gap-1 text-muted"><input type="checkbox" checked={t.allowed} disabled={!t.on} onChange={(e) => act(() => api.toolsSet(server.id, t.name, true, e.target.checked))} />Without asking</label>
                <Toggle label={`${server.name}: ${t.name}`} on={t.on} onChange={(on) => act(() => api.toolsSet(server.id, t.name, on, on && t.allowed))} />
              </li>
            ))}
          </ul>
        </details>
      )}
    </li>
  );
}

/** Shows everything there is to know before something is added. */
function Install({ offer, checked, onClose, onDone }: { offer: ToolOffer; checked: boolean; onClose: () => void; onDone: (ids: string[]) => void }) {
  const [values, setValues] = useState<Record<string, string>>({});
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const add = async () => {
    setBusy(true);
    setError('');
    try { onDone(await api.toolsInstall(offer, values)); } catch (e) { setError(api.errorText(e)); setBusy(false); }
  };
  return (
    <Modal title={`Install ${offer.name}?`} onClose={onClose}>
      <form className="flex flex-col gap-3" onSubmit={(e) => { e.preventDefault(); void add(); }}>
        <p className="text-muted">{offer.about}{offer.by && ` By ${offer.by}.`}{offer.license && ` Licence: ${offer.license}.`} {offer.link && <Link url={offer.link}>About it</Link>}</p>
        {!checked && <Note tone="warn">Nobody has checked this one: not we, and not the list it comes from. Add it only if you trust who made it.</Note>}
        {offer.note && <Note>{offer.note}</Note>}
        {offer.steps.length > 0 && <ol className="list-decimal pl-5 text-[13px] text-muted">{offer.steps.map((s) => <li key={s}>{s}</li>)}</ol>}
        {offer.fields.map((f) => (
          <Field key={f.name} label={f.label || f.name} hint={f.optional ? 'Not needed' : f.folder ? 'In full, such as D:\\My notes' : undefined}>
            {(id) => <Input id={id} type={f.secret ? 'password' : 'text'} autoComplete="off" value={values[f.name] ?? ''} onChange={(e) => setValues({ ...values, [f.name]: e.target.value })} />}
          </Field>
        ))}
        <div className="text-[13px]"><span className="text-muted">{offer.url ? 'It is on the internet, at' : 'On this computer it runs'}</span><pre className="mt-1 rounded-lg bg-raised p-2 font-mono text-[12px] break-all whitespace-pre-wrap select-text">{runs(offer)}</pre></div>
        {error && <Note tone="bad">{error}</Note>}
        <div className="flex justify-end gap-2"><Button onClick={onClose}>Cancel</Button><Button look="main" type="submit" busy={busy}>Install</Button></div>
      </form>
    </Modal>
  );
}

/** Tools a model may use in the chat. Nothing is built in: each one is added by the user here. */
export default function Tools() {
  const [view, setView] = useState<ToolsView | null>(null);
  const [error, setError] = useState('');
  const [offer, setOffer] = useState<{ offer: ToolOffer; checked: boolean } | null>(null);
  const [removing, setRemoving] = useState<ToolServer | null>(null);
  const [signing, setSigning] = useState('');
  const [text, setText] = useState('');
  const [drafts, setDrafts] = useState<ToolDraft[] | null>(null);
  const [words, setWords] = useState('');
  const [found, setFound] = useState<ToolOffer[] | null>(null);
  const [searching, setSearching] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  const look = useCallback(() => api.toolsView().then(setView, (e) => setError(api.errorText(e))), []);
  useEffect(() => {
    void look();
    const timer = setInterval(() => { if (!document.hidden) void look(); }, 1500);
    return () => clearInterval(timer);
  }, [look]);
  const act = (job: () => Promise<unknown>) => { setError(''); void job().catch((e) => setError(api.errorText(e))).finally(() => void look()); };
  // Starting shows its own problem beside the server.
  const start = (ids: string[]) => { for (const id of ids) void api.toolsStart(id).catch(() => {}).finally(() => void look()); setTimeout(() => void look(), 200); };
  if (!view) return <p role="status" className="p-6 text-muted">{error || 'Reading…'}</p>;
  const has = (id: string) => view.servers.some((s) => s.ready === id);
  return (
    <Screen title="Tools" about="What a model can do besides talking. Install one, then turn it on in a chat of the Playground. A tool is used only when you allow it." two>
      {error && <Note tone="bad"><span className="whitespace-pre-wrap">{error}</span></Note>}
      {view.servers.length > 0 && (
        <Card title="Yours">
          <ul>{view.servers.map((s) => <Server key={s.id} server={s} signing={signing === s.id} onRemove={() => setRemoving(s)}
            act={act} onStart={() => start([s.id])} onSignIn={() => { setSigning(s.id); act(() => api.toolsSignIn(s.id).finally(() => setSigning(''))); }} />)}</ul>
        </Card>
      )}
      <Card title="Ready to install">
        <ul>
          {view.ready.map((o) => (
            <li key={o.id} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
              <span className="min-w-0 flex-1"><b>{o.name}</b><span className="block text-[13px] text-muted">{o.about}</span></span>
              {has(o.id) && <span className="text-[13px] text-good">✓ Added</span>}
              <Button look={has(o.id) ? 'plain' : 'main'} aria-label={`Install ${o.name}`} onClick={() => setOffer({ offer: o, checked: true })}>{has(o.id) ? 'Add another' : 'Install'}</Button>
            </li>
          ))}
        </ul>
      </Card>
      <Card title="Add your own" side={<>
        <input ref={file} type="file" accept=".mcpb,.dxt,.zip" hidden onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = '';
          if (f) act(async () => setOffer({ offer: await api.toolsBundle(await api.base64Of(f)), checked: false }));
        }} />
        <Button onClick={() => file.current?.click()}>Add a file (.mcpb)</Button></>}>
        <TextArea label="Address, command or settings" placeholder={'https://example.com/mcp, or npx -y a-server, or {"mcpServers": …} from another program'} value={text} onChange={setText} />
        <div className="mt-2"><Button disabled={!text.trim()} onClick={() => act(async () => setDrafts(await api.toolsRead(text)))}>Add…</Button></div>
      </Card>
      <Card title="Search the official list">
        <form className="flex gap-2" onSubmit={(e) => { e.preventDefault(); if (!words.trim()) return; setSearching(true); act(() => api.toolsSearch(words).then(setFound).finally(() => setSearching(false))); }}>
          <Input aria-label="Search for tools" placeholder="github, calendar, notes…" value={words} onChange={(e) => setWords(e.target.value)} />
          <Button type="submit" busy={searching} disabled={!words.trim()}>Search</Button>
        </form>
        <p className="mt-2 text-[13px] text-muted">The list of the MCP project. Anyone can publish there, and nobody checks it.</p>
        {found && !found.length && <p className="mt-2">Nothing was found.</p>}
        <ul className="max-h-96 overflow-auto">{found?.map((o, i) => (
          <li key={i} className="flex items-center gap-3 border-t border-line py-2">
            <span className="min-w-0 flex-1"><b>{o.name}</b><span className="block text-[13px] text-muted">{o.about}</span></span>
            <Button aria-label={`Install ${o.name}`} onClick={() => setOffer({ offer: o, checked: false })}>Install</Button>
          </li>
        ))}</ul>
      </Card>
      {offer && <Install key={offer.offer.id} {...offer} onClose={() => setOffer(null)} onDone={(ids) => { setOffer(null); start(ids); }} />}
      {drafts && (
        <Confirm title={drafts.length > 1 ? `Add ${drafts.length} tools?` : `Add ${drafts[0]?.name}?`} action="Add" onClose={() => setDrafts(null)}
          onConfirm={async () => { const ids = await api.toolsAdd(text); setText(''); start(ids); }}
          text={<>This will run or be asked on your behalf. Add it only if you trust it.
            {drafts.map((d) => <span key={d.name} className="mt-2 block"><b>{d.name}</b><code className="block rounded-lg bg-raised p-2 text-[12px] break-all">{d.runs}</code>{d.secrets.length > 0 && `Kept in the key store: ${d.secrets.join(', ')}`}</span>)}</>} />
      )}
      {removing && <Confirm title={`Remove ${removing.name}?`} text="Its keys and its sign-in are deleted too." action="Remove" onClose={() => setRemoving(null)} onConfirm={async () => { await api.toolsRemove(removing.id); await look(); }} />}
    </Screen>
  );
}
