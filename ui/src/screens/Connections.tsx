import { useEffect, useState } from 'react';
import { KeyRound, Link2 } from 'lucide-react';
import * as api from '../api.ts';
import { Sections } from '../Sections.tsx';
import Connect from '../Connect.tsx';
import { ABILITIES, can, choices, dollarsToMicro, RARE, SERVICE_LABELS, settingsText } from '../logic.ts';
import { useHub } from '../state.tsx';
import { AllSwitches } from '../Table.tsx';
import type { AppEntry, Program, Service } from '../types.ts';
import { Button, Card, Confirm, Copy, cx, Field, Input, Link, Mark, ModelSelect, Note, Screen, Toast, Toggle, useSwitched } from '../ui.tsx';

const ABOUT_SET = [...ABILITIES, ...RARE];

function Editor({ app, onDone }: { app: AppEntry; onDone: () => void }) {
  const { all, reload, go } = useHub();
  const [name, setName] = useState(app.name);
  const [services, setServices] = useState<Service[] | undefined>(app.services);
  const [models, setModels] = useState<string[] | undefined>(app.models);
  const [limit, setLimit] = useState(app.monthly_limit === undefined ? '' : String(app.monthly_limit / 1e6));
  const [uses, setUses] = useState(app.uses ?? {});
  const [tools, setTools] = useState(app.tools ?? {});
  const [mayGet, setMayGet] = useState(!!app.may_get);
  const [servers, setServers] = useState<{ id: string; name: string; on: boolean }[]>([]);
  useEffect(() => { void api.toolsView().then((v) => setServers(v.servers), () => {}); }, []);
  const [search, setSearch] = useState('');
  const [dialog, setDialog] = useState<'delete' | 'key' | null>(null);
  const [message, setMessage] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const limitValue = dollarsToMicro(limit);
  const badLimit = !!limit.trim() && limitValue === undefined;
  const save = async () => {
    try {
      await api.saveApp({
        id: app.id, name, enabled: app.enabled, ...(services && { services }), ...(models && { models }), ...(Object.keys(uses).length && { uses }), tools, may_get: mayGet,
        ...(limitValue !== undefined && { monthly_limit: limitValue }),
      });
      await reload();
      onDone();
    } catch (e) { setMessage({ tone: 'bad', text: api.errorText(e) }); }
  };
  const options = choices(all.providers, all.aliases);
  const every = [...options.map((o) => o.id), ...(models ?? []).filter((m) => !options.some((o) => o.id === m))];
  const { shown, tabs } = useSwitched(every.map((id) => ({ id, on: !!models?.includes(id) })), !models, (l) => l.id.toLowerCase().includes(search.toLowerCase()));
  const flip = <T,>(list: T[], item: T) => (list.includes(item) ? list.filter((x) => x !== item) : [...list, item]);
  return (
    <Screen title={app.name} side={<><Button onClick={onDone}>Back</Button><Button look="main" disabled={!name.trim() || badLimit} onClick={() => void save()}>Save</Button></>}>
      {message && <Toast tone={message.tone} onClose={() => setMessage(null)}>{message.text}</Toast>}
      {!app.program && <Card title="Connect"><Connect appId={app.id} />
        <div className="mt-3 flex gap-2"><Copy text={() => api.appKey(app.id)} label="Copy key" /><Button onClick={() => setDialog('key')}>Make a new key</Button></div>
      </Card>}
      {app.program && !app.enabled && <Note tone="warn" side={<Button onClick={() => void api.saveApp({ ...app, enabled: true }).then(reload, (e) => setMessage({ tone: 'bad', text: api.errorText(e) }))}>Turn it on</Button>}>{app.name} is turned off.</Note>}
      <Card>
        <div className="grid grid-cols-2 gap-4">
          <Field label="Name">{(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}</Field>
          <Field label="Monthly limit in $" hint={badLimit ? <span className="text-bad">Type a number, such as 10</span> : 'Empty means no limit. Requests whose price is not known do not count.'}>
            {(id) => <Input id={id} inputMode="decimal" value={limit} aria-invalid={badLimit} onChange={(e) => setLimit(e.target.value)} />}
          </Field>
        </div>
      </Card>
      <Card title="Kinds of models" side={<><span className="text-muted">Everything</span><Toggle label="Every kind of model" on={!services} onChange={(on) => setServices(on ? undefined : [...all.services])} /></>}>
        {services ? <><div className="mb-3 flex justify-end"><AllSwitches rows={all.services.filter((s) => s !== 'reasoning').map((id) => ({ id, on: services.includes(id) }))} onSwitch={(ids, on) => setServices(on ? [...services, ...(ids as Service[])] : services.filter((x) => !ids.includes(x)))} /></div><div className="flex flex-wrap gap-x-5 gap-y-2">{all.services.filter((s) => s !== 'reasoning').map((s) => (
          <label key={s} className="flex items-center gap-2"><input type="checkbox" className="accent-accent" checked={services.includes(s)} onChange={() => setServices(flip(services, s))} />{SERVICE_LABELS[s]}</label>
        ))}</div></> : <p className="text-muted">It may use every kind of model.</p>}
      </Card>
      <Card title="Models" side={<><span className="text-muted">Everything</span><Toggle label="Every model" on={!models} onChange={(on) => setModels(on ? undefined : [])} /></>}>
        {models ? <>
          <div className="flex flex-wrap gap-2">{tabs}<Input aria-label="Search models" placeholder="Search" className="!w-auto min-w-40 flex-1" value={search} onChange={(e) => setSearch(e.target.value)} />
            <AllSwitches rows={shown} onSwitch={(ids, on) => setModels(on ? [...models, ...ids] : models.filter((m) => !ids.includes(m)))} /></div>
          <div className="mt-2 grid h-72 content-start grid-cols-2 gap-x-5 gap-y-1.5 overflow-x-hidden overflow-y-auto">
            {shown.map(({ id: m }) => (
              <label key={m} className="flex min-w-0 items-center gap-2"><input type="checkbox" className="accent-accent" checked={models.includes(m)} onChange={() => setModels(flip(models, m))} /><span className="truncate" title={m}>{m}</span></label>
            ))}
          </div>
          {!models.length && <p className="mt-2 text-warn">! Nothing is chosen, so it can use no model.</p>}
        </> : <p className="text-muted">It may use every model that is on, also ones you add later.</p>}
      </Card>
      <Card title="Downloads" side={<Toggle label={`${app.name} may download models without asking`} on={mayGet} onChange={setMayGet} />}>
        <p className="text-muted">{mayGet ? `${app.name} may have models and voices for this computer downloaded by itself. You see them in Downloads.` : `You are asked each time ${app.name} wants a model or a voice downloaded.`}</p>
      </Card>
      <Card title="Shared tools" side={<Button onClick={() => go('tools')}>Open Tools</Button>}>
        <p className="mb-2 text-muted">What {app.name} may use besides the models. You are asked before it uses one.</p>
        {!servers.length && <p className="text-muted">No tools are installed yet.</p>}
        {servers.length > 1 && <div className="mb-1 flex justify-end"><AllSwitches rows={servers.map((s) => ({ id: s.id, on: !!tools[s.id] }))}
          onSwitch={(ids, on) => setTools(on ? { ...Object.fromEntries(ids.map((id) => [id, {}])), ...tools } : Object.fromEntries(Object.entries(tools).filter(([id]) => !ids.includes(id))))} /></div>}
        <div className="divide-y divide-line">
          {servers.map((s) => {
            const free = Object.keys(tools[s.id] ?? {});
            return (
              <div key={s.id} className="flex items-center gap-3 py-2.5">
                <Mark name={s.name} />
                <span className="min-w-0 flex-1"><b>{s.name}</b>{!s.on && <span className="ml-2 text-[13px] text-warn">turned off in Tools</span>}
                  {free.length > 0 && <span className="block text-[13px] text-muted">Without asking: {free.map((t) => t.replaceAll('_', ' ')).join(', ')}</span>}</span>
                {free.length > 0 && <Button look="quiet" onClick={() => setTools({ ...tools, [s.id]: {} })}>Ask again</Button>}
                <Toggle label={`${s.name} for ${app.name}`} on={!!tools[s.id]} onChange={(on) => setTools(({ [s.id]: _, ...rest }) => (on ? { ...rest, [s.id]: {} } : rest))} />
              </div>
            );
          })}
        </div>
      </Card>
      {ABOUT_SET.some((a) => app.settings?.[a]) && <Card title={`What ${app.name} has set`}>
        <p className="mb-2 text-muted">The program remembers this here. It is used when a request of {app.name} says nothing else.</p>
        <ul className="divide-y divide-line">{ABOUT_SET.filter((a) => app.settings?.[a]).map((a) => (
          <li key={a} className="flex items-center gap-3 py-2"><b className="w-40">{SERVICE_LABELS[a]}</b><span className="min-w-0 flex-1 break-words">{settingsText(app.settings![a]!)}</span>
            <Button onClick={() => void api.forgetSettings(app.id, a).then(reload, (e) => setMessage({ tone: 'bad', text: api.errorText(e) }))}>Forget</Button></li>
        ))}</ul>
      </Card>}
      {all.one_choice ? <Card title="Its models"><p className="text-muted">{app.name} gets the models you have in use in the Hub, as every program does. To give each program its own, turn off “One choice for all programs” under Connections.</p></Card> : <Card>
        <details open={Object.keys(uses).length > 0}>
          <summary className="cursor-pointer font-semibold">More: other models only for {app.name}</summary>
          <p className="mt-1 mb-3 text-muted">Who answers when it names no model. Usually the same as for every program.</p>
          <div className="grid grid-cols-2 gap-3">
            {[...ABILITIES, ...RARE].map((a) => (
              <Field key={a} label={SERVICE_LABELS[a]}>{(id) => (
                <ModelSelect id={id} label={SERVICE_LABELS[a]} empty="The same as for every program" value={uses[a]?.[0] ?? ''} options={choices(all.providers, []).filter((o) => can(o.services, a))}
                  onChange={(next) => setUses(({ [a]: _, ...rest }) => (next ? { ...rest, [a]: [next] } : rest))} />
              )}</Field>
            ))}
            <Field label="Shortening long chats">{(id) => (
              <ModelSelect id={id} label="Shortening long chats" empty="The same as for every program" value={uses.compact?.[0] ?? ''} options={choices(all.providers, []).filter((o) => can(o.services, 'chat'))}
                onChange={(next) => setUses(({ compact: _, ...rest }) => (next ? { ...rest, compact: [next] } : rest))} />
            )}</Field>
          </div>
        </details>
      </Card>}
      <div><Button look="danger" onClick={() => setDialog('delete')}>{app.program ? 'Disconnect' : 'Delete'} {app.name}</Button></div>
      {dialog === 'delete' && <Confirm title={`${app.program ? 'Disconnect' : 'Delete'} ${app.name}?`} action={app.program ? 'Disconnect' : 'Delete'}
        text={app.program ? 'It cannot use your models until you connect it again. Its statistics stay.' : 'Programs with its key stop working. Its statistics stay.'} onClose={() => setDialog(null)}
        onConfirm={async () => { await api.deleteApp(app.id); await reload(); onDone(); }} />}
      {dialog === 'key' && <Confirm title="Make a new key?" text="The old key stops working at once. Copy the new one into your programs." action="Make a new key" onClose={() => setDialog(null)}
        onConfirm={async () => { await api.newKey(app.id); await reload(); setMessage({ tone: 'good', text: 'The new key is ready to copy.' }); }} />}
    </Screen>
  );
}

/** As they were seen last: the page is not empty while it looks again. */
let known: Program[] = [];

/** Programs that connect by themselves: what is here, what is connected, what could be. */
function Programs({ onOpen, onError }: { onOpen: (id: string) => void; onError: (text: string) => void }) {
  const { all } = useHub();
  const [programs, setPrograms] = useState(known);
  useEffect(() => {
    const look = () => void api.programs().then((list) => { known = list; setPrograms(list); }, () => {});
    look();
    // Something may have been installed meanwhile.
    window.addEventListener('focus', look);
    return () => window.removeEventListener('focus', look);
  }, []);
  const others = all.apps.filter((a) => a.program && !programs.some((p) => p.id === a.program));
  const rows = [...programs.map((p) => ({ p, app: all.apps.find((a) => a.program === p.id) })), ...others.map((app) => ({ p: undefined, app }))];
  return (
    <Card>
      {rows.map(({ p, app }) => {
        const name = app?.name ?? p?.name ?? '';
        const here = !!app || !!p?.installed;
        const run = p?.installed && <Button onClick={() => void api.openProgram(p.id).catch((e) => onError(api.errorText(e)))}>Start {p.name}</Button>;
        return (
          <div key={app?.id ?? p?.id} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
            <span className={cx('flex min-w-0 flex-1 items-center gap-3', !here && 'opacity-50 grayscale')}>
              <Mark name={name} />
              <span className="min-w-0"><b>{name}</b><span className="block text-[13px] text-muted">
                {app ? <><span className={app.enabled ? 'text-good' : 'text-warn'}>{app.enabled ? '✓ Connected' : '! Turned off'}</span> · {mayUse(app)}</>
                  : p?.installed ? `Installed, not connected. Press Connect in it, under ${p.place}. An older version may not have it yet.`
                    : `Not installed on this computer. ${p?.about}.`}
              </span></span>
            </span>
            {run}
            {app ? <Button onClick={() => onOpen(app.id)}>Permissions</Button> : p && !p.installed && <Link url={p.url}>Get it</Link>}
          </div>
        );
      })}
    </Card>
  );
}

const mayUse = (a: AppEntry) =>
  a.services?.length === 0 && !a.models?.length ? 'May use nothing yet: press Permissions' : [a.services ? `${a.services.filter((s) => s !== 'reasoning').length} kinds` : null, a.models ? `${a.models.length} models` : null, a.monthly_limit !== undefined ? `$${a.monthly_limit / 1e6} a month` : null].filter(Boolean).join(' · ') || 'May use everything';

export default function Connections({ program }: { program: string | null }) {
  const { all, reload } = useHub();
  const [open, setOpen] = useState<string | null>(program);
  const [name, setName] = useState('');
  const [error, setError] = useState('');
  const app = all.apps.find((a) => a.id === open);
  if (app) return <Editor key={`${app.id} ${JSON.stringify(app.uses ?? {})}`} app={app} onDone={() => setOpen(null)} />;
  const add = async () => {
    try {
      const made = await api.saveApp({ id: '', name, enabled: true });
      setName('');
      setError('');
      await reload();
      setOpen(made.id);
    } catch (e) { setError(api.errorText(e)); }
  };
  const keyed = all.apps.filter((a) => !a.program);
  return (
    <Screen title="Connections" about="The programs that use your models." side={<Link url="https://github.com/spasimirkirov/omni-ai-hub/blob/main/docs/connect.md">For developers: connect your own program</Link>}>
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
      <Card>
        <div className="flex items-center gap-4">
          <p className="min-w-0 flex-1"><b>One choice for all programs</b><span className="block text-[13px] text-muted">{all.one_choice ? 'Every program gets the models in use here. Change one, here or from a program, and it changes for all.' : 'Each program may have models of its own. When two of them use different ones, they are loaded in turn, and that takes time.'}</span></p>
          <Toggle label="One choice for all programs" on={all.one_choice} onChange={(on) => void api.saveSettings({ oneChoice: on }).then(reload, (e) => setError(api.errorText(e)))} />
        </div>
      </Card>
      <Sections label="Parts of Connections" parts={[
        { id: 'self', title: 'Programs that connect by themselves', icon: Link2, about: 'They find the Hub and ask. You press Allow, and nothing is copied.', body: <Programs onOpen={setOpen} onError={setError} /> },
        { id: 'key', title: 'Programs with a key', icon: KeyRound, about: 'One key works for all your programs. Give a program its own key to see what it uses, limit it, or turn it off.', body: <Card>
        {keyed.map((a) => (
          <div key={a.id} className="flex items-center gap-3 border-t border-line py-3 first:border-0 first:pt-0">
            <Mark name={a.name} />
            <span className="min-w-0 flex-1"><b>{a.name}</b><span className="block text-[13px] text-muted">{mayUse(a)}</span></span>
            <Copy text={() => api.appKey(a.id)} label="Copy key" />
            <Button onClick={() => setOpen(a.id)}>Permissions</Button>
            <Toggle label={`${a.name} is on`} on={a.enabled} onChange={(enabled) => void api.saveApp({ ...a, enabled }).then(reload, (e) => setError(api.errorText(e)))} />
          </div>
        ))}
        <form className={cx('flex gap-2', keyed.length > 0 && 'border-t border-line pt-3')} onSubmit={(e) => { e.preventDefault(); if (name.trim()) void add(); }}>
          <Input aria-label="Name of the new app" className="!w-72" placeholder="Name, such as VS Code" value={name} onChange={(e) => setName(e.target.value)} />
          <Button look="main" type="submit" disabled={!name.trim()}>Add a program</Button>
        </form>
      </Card> },
      ]} />
    </Screen>
  );
}
