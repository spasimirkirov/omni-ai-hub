import { PackagePlus, Plus, Search, Wrench } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from '../api.ts';
import { gigabytes } from '../live.ts';
import { Sections } from '../Sections.tsx';
import type { ToolDraft, ToolOffer, ToolServer, ToolsView } from '../types.ts';
import { Button, Card, Confirm, Field, Input, Link, Mark, Modal, Note, Screen, TextArea, Toggle } from '../ui.tsx';

const runs = (o: ToolOffer) => o.url || [o.program, ...o.args].join(' ');

function State({ server }: { server: ToolServer }) {
  const { state, got, size } = server.status;
  if (!server.on) return <span className="text-muted">Off</span>;
  if (state === 'downloading') return <span className="text-accent">Downloading{size ? ` ${gigabytes(got)} of ${gigabytes(size)}` : '…'}</span>;
  if (state === 'starting') return <span className="text-accent">Starting…</span>;
  if (state === 'ready') return <span className="text-good">● Ready</span>;
  if (state === 'set_up') return <span className="text-warn">Needs its settings</span>;
  if (state === 'sign_in') return <span className="text-warn">Sign in first</span>;
  if (state === 'failed') return <span className="text-bad">Did not start</span>;
  return <span className="text-muted">Starts when it is used</span>;
}

function Server({ server, act, signing, onSignIn, onStart, onRemove, onSettings }:
  { server: ToolServer; act: (job: () => Promise<unknown>) => void; signing: boolean; onSignIn: () => void; onStart: () => void; onRemove: () => void; onSettings: () => void }) {
  const { state, problem } = server.status;
  const busy = state === 'downloading' || state === 'starting';
  return (
    <li className="border-t border-line py-3 first:border-0">
      <div className="flex items-center gap-3">
        <Mark name={server.name} />
        <span className="min-w-0 flex-1" title={server.runs}><b>{server.name}</b><span className="block text-[13px]"><State server={server} /></span></span>
        {signing ? <Button onClick={() => void api.cancelSignIn()}>Cancel the sign-in</Button>
          : server.on && state !== 'set_up' && (state === 'sign_in' ? <Button look="main" onClick={onSignIn}>Sign in</Button>
            : state === 'ready' ? <Button onClick={() => act(() => api.toolsStop(server.id))}>Stop</Button>
              : <Button busy={busy} onClick={onStart}>{state === 'failed' ? 'Try again' : 'Start'}</Button>)}
        {server.fields.length > 0 && <Button look={state === 'set_up' ? 'main' : 'plain'} aria-label={`Settings of ${server.name}`} onClick={onSettings}>Settings</Button>}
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

/** Shows everything there is to know before something is added. What it needs is filled in later, in its settings. */
function Install({ offer, checked, onClose, onDone }: { offer: ToolOffer; checked: boolean; onClose: () => void; onDone: (id: string) => void }) {
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const add = async () => {
    setBusy(true);
    setError('');
    try { onDone(await api.toolsInstall(offer)); } catch (e) { setError(api.errorText(e)); setBusy(false); }
  };
  return (
    <Modal title={`Install ${offer.name}?`} onClose={onClose}>
      <div className="flex flex-col gap-3">
        <p className="text-muted">{offer.about}{offer.by && ` By ${offer.by}.`}{offer.license && ` Licence: ${offer.license}.`} {offer.link && <Link url={offer.link}>About it</Link>}</p>
        {!checked && <Note tone="warn">Nobody has checked this one: not we, and not the list it comes from. Add it only if you trust who made it.</Note>}
        {offer.note && <Note>{offer.note}</Note>}
        {!offer.fields.length && <Steps steps={offer.steps} />}
        <div className="text-[13px]"><span className="text-muted">{offer.url ? 'It is on the internet, at' : 'On this computer it runs'}</span><pre className="mt-1 rounded-lg bg-raised p-2 font-mono text-[12px] break-all whitespace-pre-wrap select-text">{runs(offer)}</pre></div>
        {error && <Note tone="bad">{error}</Note>}
        <div className="flex justify-end gap-2"><Button onClick={onClose}>Cancel</Button><Button look="main" data-first busy={busy} onClick={() => void add()}>Install</Button></div>
      </div>
    </Modal>
  );
}

const Steps = ({ steps }: { steps: string[] }) => (steps.length ? <ol className="list-decimal pl-5 text-[13px] text-muted">{steps.map((s) => <li key={s}>{s}</li>)}</ol> : null);

function Folders({ label, value, onChange, disabled }: { label: string; value: string; onChange: (v: string) => void; disabled: boolean }) {
  const [typed, setTyped] = useState('');
  const list = value.split('\n').filter(Boolean);
  const add = (folder: string) => { if (folder.trim()) onChange([...new Set([...list, folder.trim()])].join('\n')); setTyped(''); };
  return (
    <div className={disabled ? 'opacity-50' : ''}>
      <p className="mb-1 font-medium">{label}</p>
      {!list.length && <p className="text-[13px] text-muted">None yet: it has only an empty folder of its own.</p>}
      <ul>{list.map((f) => (
        <li key={f} className="flex items-center gap-2 border-t border-line py-1 first:border-0"><span className="min-w-0 flex-1 truncate" title={f}>{f}</span>
          <Button look="quiet" disabled={disabled} aria-label={`Remove ${f}`} onClick={() => onChange(list.filter((x) => x !== f).join('\n'))}>Remove</Button></li>
      ))}</ul>
      <div className="mt-2 flex gap-2">
        <Input aria-label="Another folder" placeholder="Or write it in full, such as D:\My notes" disabled={disabled} value={typed} onChange={(e) => setTyped(e.target.value)}
          onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); add(typed); } }} />
        <Button disabled={disabled} onClick={() => (typed.trim() ? add(typed) : void api.pickFolder().then((f) => f && add(f)))}>{typed.trim() ? 'Add it' : 'Choose a folder…'}</Button>
      </div>
    </div>
  );
}

/** What an installed tool may do and needs. */
function Settings({ server, onClose, onDone }: { server: ToolServer; onClose: () => void; onDone: () => void }) {
  const [values, setValues] = useState(server.values);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const set = (name: string, value: string) => setValues({ ...values, [name]: value });
  const full = values['full'] === 'true';
  const save = async () => {
    setBusy(true);
    setError('');
    try { await api.toolsSetUp(server.id, values); onDone(); } catch (e) { setError(api.errorText(e)); setBusy(false); }
  };
  return (
    <Modal title={`Settings of ${server.name}`} onClose={onClose}>
      <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <Steps steps={server.steps} />
        {server.fields.map((f) => {
          if (f.many) return <Folders key={f.name} label={f.label} value={values[f.name] ?? ''} onChange={(v) => set(f.name, v)} disabled={full} />;
          if (f.switch) return (
            <div key={f.name}>
              <div className="flex items-center justify-between gap-4"><span className="font-medium">{f.label}</span><Toggle label={f.label} on={values[f.name] === 'true'} onChange={(on) => set(f.name, on ? 'true' : '')} /></div>
              {values[f.name] === 'true' && <div className="mt-2"><Note tone="warn">No folder is closed to it: it can read, change and overwrite any file you can. You are still asked before each use, unless you allow a tool for always.</Note></div>}
            </div>
          );
          const there = f.secret && server.secrets.includes(f.name);
          return (
            <Field key={f.name} label={f.label || f.name} hint={there ? 'Saved. Write a new one only to change it.' : f.optional ? 'Not needed' : undefined}>
              {(id) => <span className="flex gap-2"><Input id={id} type={f.secret ? 'password' : 'text'} autoComplete="off" value={values[f.name] ?? ''} onChange={(e) => set(f.name, e.target.value)} />
                {f.folder && <Button onClick={() => void api.pickFolder().then((v) => v && set(f.name, v))}>Choose…</Button>}</span>}
            </Field>
          );
        })}
        {error && <Note tone="bad">{error}</Note>}
        <div className="flex justify-end gap-2"><Button onClick={onClose}>Cancel</Button><Button look="main" type="submit" busy={busy}>Save</Button></div>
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
  const [setting, setSetting] = useState<ToolServer | null>(null);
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
  // One that cannot start without its settings shows them at once.
  const installed = async (id: string) => {
    const next = await api.toolsView();
    setView(next);
    const made = next.servers.find((s) => s.id === id);
    if (made?.status.state === 'set_up') setSetting(made); else start([id]);
  };
  if (!view) return <p role="status" className="p-6 text-muted">{error || 'Reading…'}</p>;
  const has = (id: string) => view.servers.some((s) => s.ready === id);
  return (
    <Screen title="Tools" about="What a model can do besides talking. Install one, then turn it on in a chat of the Playground. A tool is used only when you allow it.">
      {error && <Note tone="bad"><span className="whitespace-pre-wrap">{error}</span></Note>}
      <Sections label="Jump to" parts={[
        ...(view.servers.length > 0 ? [{ id: 'yours', title: 'Yours', icon: Wrench, about: 'They start by themselves when a chat uses them.', body: (
        <Card>
          <ul>{view.servers.map((s) => <Server key={s.id} server={s} signing={signing === s.id} onRemove={() => setRemoving(s)} onSettings={() => setSetting(s)}
            act={act} onStart={() => start([s.id])} onSignIn={() => { setSigning(s.id); act(() => api.toolsSignIn(s.id).finally(() => setSigning(''))); }} />)}</ul>
        </Card>
        ) }] : []),
        ...(view.ready.some((o) => !has(o.id)) ? [{ id: 'ready', title: 'Ready to install', icon: PackagePlus, about: 'Checked by us. Installed once, with one click.', body: (
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3">
          {view.ready.filter((o) => !has(o.id)).map((o) => (
            <li key={o.id} className="flex items-center gap-3 rounded-2xl border border-line bg-panel p-4">
              <Mark name={o.name} />
              <span className="min-w-0 flex-1"><b>{o.name}</b><span className="block text-[13px] text-muted">{o.about}</span></span>
              <Button look="main" aria-label={`Install ${o.name}`} onClick={() => setOffer({ offer: o, checked: true })}>Install</Button>
            </li>
          ))}
        </ul>
        ) }] : []),
        { id: 'search', title: 'Search for more', icon: Search, about: 'The official list of the MCP project. Anyone can publish there, and nobody checks it.', body: (
      <Card>
        <form className="flex gap-2" onSubmit={(e) => { e.preventDefault(); if (!words.trim()) return; setSearching(true); act(() => api.toolsSearch(words).then(setFound).finally(() => setSearching(false))); }}>
          <Input aria-label="Search for tools" placeholder="github, calendar, notes…" value={words} onChange={(e) => setWords(e.target.value)} />
          <Button type="submit" busy={searching} disabled={!words.trim()}>Search</Button>
        </form>
        {found && !found.length && <p className="mt-2">Nothing was found.</p>}
        <ul className="max-h-96 overflow-auto">{found?.map((o, i) => (
          <li key={i} className="flex items-center gap-3 border-t border-line py-2">
            <span className="min-w-0 flex-1"><b>{o.name}</b><span className="block text-[13px] text-muted">{o.about}</span></span>
            {has(o.id) ? <span className="text-good">✓ Installed</span> : <Button aria-label={`Install ${o.name}`} onClick={() => setOffer({ offer: o, checked: false })}>Install</Button>}
          </li>
        ))}</ul>
      </Card>
        ) },
        { id: 'own', title: 'Add your own', icon: Plus, about: 'An address, a command, or the settings another program uses.', body: (
      <Card>
        <input ref={file} type="file" accept=".mcpb,.dxt,.zip" hidden onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = '';
          if (f) act(async () => setOffer({ offer: await api.toolsBundle(await api.base64Of(f)), checked: false }));
        }} />
        <TextArea label="Address, command or settings" placeholder={'https://example.com/mcp, or npx -y a-server, or {"mcpServers": …} from another program'} value={text} onChange={setText} />
        <div className="mt-3 flex gap-2"><Button look="main" disabled={!text.trim()} onClick={() => act(async () => setDrafts(await api.toolsRead(text)))}>Add…</Button><Button onClick={() => file.current?.click()}>Add a file (.mcpb)</Button></div>
      </Card>
        ) },
      ]} />
      {offer && <Install key={offer.offer.id} {...offer} onClose={() => setOffer(null)} onDone={(id) => { setOffer(null); void installed(id); }} />}
      {setting && <Settings key={setting.id} server={setting} onClose={() => setSetting(null)} onDone={() => { const { id } = setting; setSetting(null); start([id]); }} />}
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
