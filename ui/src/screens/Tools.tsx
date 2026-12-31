import { PackagePlus, Plus, Search, Wrench } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import * as api from '../api.ts';
import { gigabytes } from '../live.ts';
import { Tabs } from '../Sections.tsx';
import { AllSwitches } from '../Table.tsx';
import type { ToolDraft, ToolOffer, ToolServer, ToolsView } from '../types.ts';
import { Button, Card, Confirm, cx, Field, Input, Link, Linked, Mark, Modal, Note, Screen, TextArea, Toast, Toggle } from '../ui.tsx';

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
  return <span className="text-muted">✓ Installed. Starts when it is used{server.auto_start && ', and with the Hub'}</span>;
}

interface Doing {
  act: (job: () => Promise<unknown>) => void; installing: string[]; signing: string;
  signIn: (id: string) => void; start: (id: string) => void; remove: (s: ToolServer) => void; settings: (s: ToolServer) => void; more: (s: ToolServer) => void;
}

/** An installed tool. Its line keeps its height: only the words and the buttons change. */
const intoView = (li: HTMLElement | null) => li?.scrollIntoView({ block: 'nearest' });

function Line({ server, doing, here }: { server: ToolServer; doing: Doing; here: boolean }) {
  const { state, problem } = server.status;
  const busy = state === 'downloading' || state === 'starting';
  const slot = 'w-24 !px-2';
  return (
    <li ref={here ? intoView : undefined} aria-current={here || undefined}
      className={cx('flex h-[72px] items-center gap-3 border-t border-line first:border-0', here && '-mx-2 rounded-lg bg-raised px-2 outline-2 outline-accent')}>
      <Mark name={server.name} />
      <span className="min-w-0 flex-1" title={server.runs}>
        <b className="block truncate">{server.name}</b>
        <span className="flex h-5 items-center gap-2 text-[13px]"><State server={server} />
          {problem ? <Button look="quiet" className="!px-1 !py-0" onClick={() => doing.more(server)}>Why?</Button>
            : server.tools.length > 0 && <Button look="quiet" className="!px-1 !py-0" onClick={() => doing.more(server)}>What it can do ({server.tools.length})</Button>}
        </span>
      </span>
      {doing.signing === server.id ? <Button className={slot} onClick={() => void api.cancelSignIn()}>Cancel</Button>
        : busy ? <Button className={slot} aria-label={`Cancel ${server.name}`} onClick={() => doing.act(() => api.toolsStop(server.id))}>Cancel</Button>
          : server.on && state !== 'set_up' && (state === 'sign_in' ? <Button look="main" className={slot} onClick={() => doing.signIn(server.id)}>Sign in</Button>
            : state === 'ready' ? <Button className={slot} onClick={() => doing.act(() => api.toolsStop(server.id))}>Stop</Button>
              : <Button className={slot} onClick={() => doing.start(server.id)}>{state === 'failed' ? 'Try again' : 'Start'}</Button>)}
      {server.fields.length > 0 && <Button className={slot} look={state === 'set_up' ? 'main' : 'plain'} aria-label={`Settings of ${server.name}`} onClick={() => doing.settings(server)}>Settings</Button>}
      <Button look="danger" className={slot} aria-label={`Remove ${server.name}`} onClick={() => doing.remove(server)}>Remove</Button>
      <span className="flex items-center gap-2 border-l border-line pl-3 text-[13px] text-muted" title="Starts together with the Hub, so its first use does not wait">Auto start
        <Toggle label={`Auto start ${server.name}`} disabled={!server.on} on={server.auto_start} onChange={(on) => doing.act(() => api.toolsAutoStart(server.id, on))} /></span>
      <span className="flex items-center gap-2 border-l border-line pl-3 text-[13px] text-muted">On
        <Toggle label={server.name} on={server.on} onChange={(on) => doing.act(() => api.toolsSwitch(server.id, on))} /></span>
    </li>
  );
}

/** What can be installed. It never leaves the list: its button says how far it is. */
function Offered({ offer, server, doing, onInstall }: { offer: ToolOffer; server: ToolServer | undefined; doing: Doing; onInstall: () => void }) {
  // Also when the page was left and opened again.
  const installing = !!server && (doing.installing.includes(server.id) || server.status.state === 'downloading');
  return (
    <li className="flex h-[104px] items-center gap-4 rounded-2xl border border-line bg-panel px-5">
      <Mark name={offer.name} />
      <span className="min-w-0 flex-1"><b className="block truncate">{offer.name}</b>
        <span className="line-clamp-3 text-[13px] text-muted" title={offer.about}>{installing ? <State server={server} /> : offer.about}</span></span>
      <span className="flex w-32 shrink-0 flex-col items-stretch gap-1">
        {!server ? <Button look="main" aria-label={`Install ${offer.name}`} onClick={onInstall}>Install</Button>
          : installing ? <><Button look="main" busy>Installing…</Button><Button look="quiet" className="!py-0 text-[13px]" aria-label={`Cancel ${offer.name}`} onClick={() => doing.act(() => api.toolsRemove(server.id))}>Cancel</Button></>
            : <Button disabled>✓ Installed</Button>}
      </span>
    </li>
  );
}

/** What it can do, and why it did not start. */
function More({ server, act, onClose }: { server: ToolServer; act: Doing['act']; onClose: () => void }) {
  return (
    <Modal title={server.name} onClose={onClose}>
      {server.status.problem && <Note tone="bad"><span className="whitespace-pre-wrap select-text">{server.status.problem}</span></Note>}
      {server.tools.length > 1 && <div className="mb-2 flex justify-end"><AllSwitches rows={server.tools.map((t) => ({ id: t.name, on: t.on }))}
        onSwitch={(ids, on) => act(async () => { for (const t of server.tools) if (ids.includes(t.name)) await api.toolsSet(server.id, t.name, on, on && t.allowed); })} /></div>}
      <ul className="max-h-[60vh] overflow-x-hidden overflow-y-auto">
        {server.tools.map((t) => (
          <li key={t.name} className="flex items-center gap-3 border-t border-line py-1.5 text-[13px] first:border-0">
            <span className="min-w-0 flex-1"><b>{t.title || t.name}</b>{t.changed && <span className="ml-2 text-warn">Changed: asks again</span>}<span className="line-clamp-4 text-muted" title={t.about}>{t.about}</span></span>
            <label className="flex items-center gap-1 text-muted"><input type="checkbox" checked={t.allowed} disabled={!t.on} onChange={(e) => act(() => api.toolsSet(server.id, t.name, true, e.target.checked))} />Without asking</label>
            <Toggle label={`${server.name}: ${t.name}`} on={t.on} onChange={(on) => act(() => api.toolsSet(server.id, t.name, on, on && t.allowed))} />
          </li>
        ))}
      </ul>
    </Modal>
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

const Steps = ({ steps }: { steps: string[] }) => (steps.length ? <ol className="list-decimal pl-5 text-[13px] text-muted">{steps.map((s) => <li key={s}><Linked text={s} /></li>)}</ol> : null);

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

type Tab = 'yours' | 'ready' | 'search' | 'own';
const GRID = 'grid grid-cols-[repeat(auto-fill,minmax(400px,1fr))] gap-3';

/** What was seen last: shown at once, until the new look is ready. */
let last: ToolsView | null = null;

/** Tools a model may use in the chat. Nothing is built in: each one is added by the user here. */
export default function Tools({ wanted }: { wanted: string | null }) {
  const [view, setView] = useState(wanted ? null : last);
  const [error, setError] = useState('');
  const [offer, setOffer] = useState<{ offer: ToolOffer; checked: boolean } | null>(null);
  const [removing, setRemoving] = useState<ToolServer | null>(null);
  const [setting, setSetting] = useState<ToolServer | null>(null);
  const [signing, setSigning] = useState('');
  const [installing, setInstalling] = useState<string[]>([]);
  const [more, setMore] = useState('');
  const [opened, setOpened] = useState<Tab | null>(null);
  const [text, setText] = useState('');
  const [drafts, setDrafts] = useState<ToolDraft[] | null>(null);
  const [words, setWords] = useState('');
  const [found, setFound] = useState<ToolOffer[] | null>(null);
  const [searching, setSearching] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  // A program sent the user to one tool: what is left to do for it opens by itself, once.
  const [asked, setAsked] = useState(wanted);
  const wish = asked && view ? view.servers.find((s) => s.id === asked || s.ready === asked) : undefined;
  useEffect(() => {
    if (!asked || !view) return;
    setAsked(null);
    if (wish?.status.state === 'set_up') setSetting(wish);
    const ready = !wish && view.ready.find((o) => o.id === asked);
    if (ready) { setOpened('ready'); setOffer({ offer: ready, checked: true }); }
  }, [asked, view, wish]);
  const look = useCallback(() => api.toolsView().then((seen) => { last = seen; setView(seen); }, (e) => setError(api.errorText(e))), []);
  useEffect(() => {
    void look();
    const timer = setInterval(() => { if (!document.hidden) void look(); }, 1500);
    return () => clearInterval(timer);
  }, [look]);
  const act = (job: () => Promise<unknown>) => { setError(''); void job().catch((e) => setError(api.errorText(e))).finally(() => void look()); };
  // Starting shows its own problem beside the server.
  const start = (ids: string[], first = false) => {
    if (first) setInstalling((all) => [...all, ...ids]);
    for (const id of ids) void api.toolsStart(id).catch(() => {}).finally(() => { setInstalling((all) => all.filter((x) => x !== id)); void look(); });
    setTimeout(() => void look(), 200);
  };
  // One that cannot start without its settings shows them at once.
  const installed = async (id: string) => {
    const next = await api.toolsView();
    setView(next);
    // The page stays the one it was opened on.
    setOpened((t) => t ?? 'ready');
    const made = next.servers.find((s) => s.id === id);
    if (made?.status.state === 'set_up') setSetting(made); else start([id], true);
  };
  if (!view) return <p role="status" className="p-6 text-muted">{error || 'Reading…'}</p>;
  const of = (o: ToolOffer) => view.servers.find((s) => s.ready === o.id);
  const tab = opened ?? (view.servers.length ? 'yours' : 'ready');
  const seen = view.servers.find((s) => s.id === more);
  const doing: Doing = {
    act, installing, signing, start: (id) => start([id]), remove: setRemoving, settings: setSetting, more: (s) => setMore(s.id),
    signIn: (id) => { setSigning(id); act(() => api.toolsSignIn(id).finally(() => setSigning(''))); },
  };
  return (
    <Screen title="Tools" about="What a model can do besides talking. The model takes the tool it needs by itself, in every chat of the Playground, and asks you before it uses it.">
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
      <Tabs<Tab> label="Tools" open={tab} onOpen={setOpened} tabs={[
        { id: 'yours', title: 'Yours', icon: Wrench, count: view.servers.length }, { id: 'ready', title: 'Ready to install', icon: PackagePlus },
        { id: 'search', title: 'Search for more', icon: Search }, { id: 'own', title: 'Add your own', icon: Plus },
      ]}>
        {tab === 'yours' && (view.servers.length > 0
          ? <Card className="!py-1">{view.servers.length > 1 && <div className="flex justify-end border-b border-line py-2"><AllSwitches rows={view.servers} onSwitch={(ids, on) => act(async () => { for (const id of ids) await api.toolsSwitch(id, on); })} /></div>}<ul>{view.servers.map((s) => <Line key={s.id} here={!!wanted && (s.id === wanted || s.ready === wanted)} server={s} doing={doing} />)}</ul></Card>
          : <div className="grid place-items-center gap-3 py-16 text-muted"><Wrench size={28} aria-hidden /><p>Nothing is installed yet.</p><Button look="main" onClick={() => setOpened('ready')}>See what is ready to install</Button></div>)}
        {tab === 'ready' && <ul className={GRID}>{view.ready.filter((o) => !o.on_request).map((o) => <Offered key={o.id} offer={o} server={of(o)} doing={doing} onInstall={() => setOffer({ offer: o, checked: true })} />)}</ul>}
        {tab === 'search' && <div className="flex flex-col gap-4">
          <p className="text-muted">The official list of the MCP project. Anyone can publish there, and nobody checks it.</p>
          <form className="flex max-w-3xl gap-2" onSubmit={(e) => { e.preventDefault(); if (!words.trim()) return; setSearching(true); act(() => api.toolsSearch(words).then(setFound).finally(() => setSearching(false))); }}>
            <Input aria-label="Search for tools" placeholder="github, calendar, notes…" value={words} onChange={(e) => setWords(e.target.value)} />
            <Button look="main" type="submit" busy={searching} disabled={!words.trim()}>Search</Button>
          </form>
          {found && !found.length && <p>Nothing was found.</p>}
          <ul className={GRID}>{found?.map((o, i) => <Offered key={i} offer={o} server={of(o)} doing={doing} onInstall={() => setOffer({ offer: o, checked: false })} />)}</ul>
        </div>}
        {tab === 'own' && <Card className="max-w-3xl">
          <p className="mb-3 text-muted">An address, a command, or the settings another program uses.</p>
          <input ref={file} type="file" accept=".mcpb,.dxt,.zip" hidden onChange={(e) => {
            const f = e.target.files?.[0];
            e.target.value = '';
            if (f) act(async () => setOffer({ offer: await api.toolsBundle(await api.base64Of(f)), checked: false }));
          }} />
          <TextArea label="Address, command or settings" rows={5} placeholder={'https://example.com/mcp, or npx -y a-server, or {"mcpServers": …} from another program'} value={text} onChange={setText} />
          <div className="mt-3 flex gap-2"><Button look="main" disabled={!text.trim()} onClick={() => act(async () => setDrafts(await api.toolsRead(text)))}>Add…</Button><Button onClick={() => file.current?.click()}>Add a file (.mcpb)</Button></div>
        </Card>}
      </Tabs>
      {offer && <Install key={offer.offer.id} {...offer} onClose={() => setOffer(null)} onDone={(id) => { setOffer(null); if (tab === 'own') setOpened('yours'); void installed(id); }} />}
      {setting && <Settings key={setting.id} server={setting} onClose={() => setSetting(null)} onDone={() => { const { id } = setting; setSetting(null); start([id]); }} />}
      {drafts && (
        <Confirm title={drafts.length > 1 ? `Add ${drafts.length} tools?` : `Add ${drafts[0]?.name}?`} action="Add" onClose={() => setDrafts(null)}
          onConfirm={async () => { const ids = await api.toolsAdd(text); setText(''); setOpened('yours'); start(ids); }}
          text={<>This will run or be asked on your behalf. Add it only if you trust it.
            {drafts.map((d) => <span key={d.name} className="mt-2 block"><b>{d.name}</b><code className="block rounded-lg bg-raised p-2 text-[12px] break-all">{d.runs}</code>{d.secrets.length > 0 && `Kept in the key store: ${d.secrets.join(', ')}`}</span>)}</>} />
      )}
      {seen && <More server={seen} act={act} onClose={() => setMore('')} />}
      {removing && <Confirm title={`Remove ${removing.name}?`} text="Its keys and its sign-in are deleted too." action="Remove" onClose={() => setRemoving(null)} onConfirm={async () => { await api.toolsRemove(removing.id); await look(); }} />}
    </Screen>
  );
}
