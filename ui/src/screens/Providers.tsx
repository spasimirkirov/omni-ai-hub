import { Blend, Blocks, Download as DownloadIcon, KeyRound, Layers, Settings2 } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import * as api from '../api.ts';
import { COMFY_STEPS, ComfyError, ComfyFlows, ComfyGet, ComfySaved, ComfySetup, ComfySwitch, comfyTabs, useComfy, useSide, comfyModel, DeleteModel, LeftOver } from '../Comfy.tsx';
import type { ComfyTab } from '../Comfy.tsx';
import Loras from '../Loras.tsx';
import { GetWorkflows } from '../GetWorkflows.tsx';
import { Packs } from '../Packs.tsx';
import GetLoras from '../GetLoras.tsx';
import GetModels from '../GetModels.tsx';
import { CivitaiCard } from '../Civitai.tsx';
import { HuggingFaceCard } from '../HuggingFace.tsx';
import { isHttpRemote, joinBaseUrl, splitBaseUrl } from '../endpoint.ts';
import type { ModelLine } from '../logic.ts';
import { allowedServices, does, doing, dollarsToMicro, inUse, modelLines, perMillion, presetForKey, SERVICE_LABELS, toggleService } from '../logic.ts';
import { ABILITY_ICONS } from '../icons.tsx';
import { Tabs } from '../Sections.tsx';
import SignIn from '../SignIn.tsx';
import { useHub } from '../state.tsx';
import { partOf } from '../downloads.ts';
import { saysOf, useDownload, useWork } from '../working.ts';
import { EngineVoices } from '../EngineVoices.tsx';
import { OwnVoices } from '../OwnVoices.tsx';
import { SpeechHere } from '../SpeechHere.tsx';
import { AllSwitches, DataTable, Filters, usePicked } from '../Table.tsx';
import type { Column } from '../Table.tsx';
import type { KeyChange, ModelEntry, OfferedModel, Preset, Provider, ProviderDraft, Service } from '../types.ts';
import { Button, Card, Chips, Confirm, cx, Field, Input, Link, Loading, Mark, Modal, Note, Screen, Tabs as Switch, Toast, Toggle, useSwitched } from '../ui.tsx';

const GROUPS: [Preset['category'], string][] = [
  ['local', 'On your own computers'], ['own', 'Voices and hearing on this computer'], ['cloud', 'Online accounts'], ['custom', 'Anything else'],
  ['unofficial', 'Free voices, no account, unofficial'],
];

/** What was added, by what it is for. The first that fits: an account that talks and draws too is under language models. */
const FOR: [string, Service[]][] = [
  ['Language models', ['chat', 'vision', 'reasoning', 'decision', 'embeddings', 'rerank']], ['Pictures and videos', ['images', 'video']], ['Voices', ['tts']], ['Hearing', ['stt']],
];
function byUse(providers: Provider[], presetOf: (id: string) => Preset): [string, Provider[]][] {
  const place = (p: Provider) => {
    const preset = presetOf(p.preset);
    // One's own server can be anything: what is on there says it.
    const does = preset.category === 'custom' && p.models.length ? p.models.flatMap((m) => m.services) : preset.services;
    return FOR.findIndex(([, services]) => services.some((s) => does.includes(s)));
  };
  return FOR.map(([title], n): [string, Provider[]] => [title, providers.filter((p) => Math.max(0, place(p)) === n)]).filter(([, list]) => list.length > 0);
}

const KINDS: Service[] = ['chat', 'vision', 'images', 'video', 'tts', 'stt', 'decision', 'embeddings', 'rerank'];

const NoKeyYet = ({ onAdded }: { onAdded: (p: Provider) => void }) => (
  <div className="flex items-start justify-between gap-4 rounded-2xl border border-line bg-panel p-5">
    <span><b>No key yet?</b><span className="block text-[13px] text-muted">Sign in to OpenRouter in your browser. Its key comes by itself.</span></span>
    <SignIn onAdded={onAdded} />
  </div>
);

/** The key says whose it is. */
function ByKey({ onAdded }: { onAdded: (p: Provider) => void }) {
  const { presets } = useHub();
  const [key, setKey] = useState('');
  const [state, setState] = useState({ busy: false, error: '' });
  const found = presetForKey(key, presets);
  const add = async () => {
    if (!found || state.busy) return;
    setState({ busy: true, error: '' });
    try { onAdded(await api.quickAdd(found.id, key)); } catch (e) { setState({ busy: false, error: api.errorText(e) }); }
  };
  return (
    <div className="rounded-2xl border border-line bg-panel p-5">
      <form className="flex items-end gap-2" onSubmit={(e) => { e.preventDefault(); void add(); }}>
        <div className="flex-1">
          <Field label="Paste an API key" hint={found ? `Recognised: ${found.name}` : key.trim() ? 'Not recognised by its beginning. Look for the provider under what it does.' : 'The Hub recognises whose it is'}>
            {(id) => <Input id={id} type="password" value={key} onChange={(e) => setKey(e.target.value)} />}
          </Field>
        </div>
        <Button look="main" type="submit" className="mb-[26px]" busy={state.busy} disabled={!found}>Add {found?.name}</Button>
      </form>
      {state.error && <Note tone="bad">{state.error}</Note>}
    </div>
  );
}

const CARDS = 'grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-3';

const CARD = 'flex h-full w-full items-start gap-3 rounded-2xl border border-line bg-panel p-5 text-left transition hover:border-accent';

/** One that was added. */
function Added({ provider, onOpen, side }: { provider: Provider; onOpen: () => void; side?: boolean }) {
  const { all } = useHub();
  const trouble = all.troubles.find((t) => t.model.startsWith(`${provider.id}/`));
  const kinds = allowedServices([...new Set(provider.models.flatMap((m) => m.services))]).filter((s) => provider.models.some((m) => m.services.includes(s)));
  return (
    <button type="button" onClick={onOpen} className={CARD}>
      <Mark name={provider.name} />
      <span className="min-w-0 flex-1">
        <b>{provider.name}</b> <span className="text-muted">· {provider.models.length} on · {provider.local ? 'local' : 'online'}</span>
        <span className="block truncate text-[13px] text-muted">{provider.base_url}{provider.key_hint && ` · ${provider.key_hint}`}</span>
        <span className="mt-1 block"><Chips services={kinds} /></span>
        {provider.key_missing && <span className="mt-1 block text-[13px] text-warn">! Paste its key again</span>}
        {trouble && <span className="mt-1 block text-[13px] text-warn">! {trouble.message}</span>}
      </span>
      {side && <span className="shrink-0 text-[13px] font-semibold text-good">✓ Added</span>}
    </button>
  );
}

/** What has to be done on the other computer. */
const ELSEWHERE: Record<string, string> = {
  'ollama-local': 'On the other computer set OLLAMA_HOST=0.0.0.0 and start Ollama again.',
  'lmstudio-local': 'On the other computer open LM Studio › Developer, turn on Serve on Local Network and start the server.',
  comfyui: 'On the other computer start ComfyUI with --listen. The Hub uses it while it runs, and does not start it or download into it.',
};
const shortName = (preset: Preset) => preset.name.replace(/ \(.*\)$/, '');

/** One that can be added, with how far its download is. */
function ToAdd({ preset, another, onChoose }: { preset: Preset; another?: boolean; onChoose: () => void }) {
  const key = `speech/${preset.id}`;
  const [job, got] = [useWork(key), useDownload(key)];
  const says = saysOf(got, job);
  const part = got?.state === 'now' && !got.note ? partOf(got) : null;
  return (
    <button type="button" onClick={onChoose} className={CARD}>
      <Mark name={preset.name} />
      <span className="min-w-0 flex-1"><b>{another ? `Another ${shortName(preset)}` : preset.name}</b><span className="block text-[13px] text-muted">{another ? 'On another computer in your home network, or here with another port. Use one for chat and another for seeing or pictures.' : preset.description}</span><span className="mt-1 block"><Chips services={preset.services} /></span>
        {job.error && !says && <span className="mt-1 block text-[13px] text-warn">! It did not work. Open it to see why</span>}</span>
      {says ? <span className="w-32 shrink-0 text-right text-[13px] font-semibold text-accent tabular-nums">{says}
        <span className="mt-2 block h-1.5 overflow-hidden rounded-full bg-raised"><span className={cx('block h-full rounded-full bg-accent', part === null && 'going')} style={{ width: `${part ?? 33}%` }} /></span></span>
        : <span className="shrink-0 rounded-lg bg-accent px-3 py-1 text-[13px] font-semibold text-on-accent">Add</span>}
    </button>
  );
}

/** All that can do one thing, added or not, each in its place. */
function Offered({ able, presetOf, onOpen, onChoose }: { able: Service; presetOf: (id: string) => Preset; onOpen: (p: Provider) => void; onChoose: (p: Preset, another: boolean) => void }) {
  const { all, presets } = useHub();
  const [where, setWhere] = useState<'all' | 'here' | 'online'>('all');
  const place = (p: Preset) => (p.category === 'local' || p.category === 'own' ? 'here' : p.category === 'custom' ? 'both' : 'online');
  const fitting = presets.filter((p) => p.services.includes(able));
  const both = fitting.some((p) => place(p) === 'here') && fitting.some((p) => place(p) === 'online');
  const shown = fitting.filter((p) => !both || where === 'all' || place(p) === 'both' || place(p) === where).sort((a, b) => a.services.length - b.services.length);
  const cards = (preset: Preset) => {
    const added = all.providers.filter((p) => presetOf(p.preset).id === preset.id);
    // There can be many servers of one's own: another one can always be added.
    const another = !!added.length && preset.category === 'local';
    const more = !added.length || another || preset.category === 'custom';
    return [
      ...added.map((p) => <li key={p.id}><Added provider={p} onOpen={() => onOpen(p)} side /></li>),
      ...(more ? [<li key={preset.id}><ToAdd preset={preset} another={another} onChoose={() => onChoose(preset, another)} /></li>] : []),
    ];
  };
  return <>
    {both && <div className="flex"><Switch label="Where it runs" value={where} onChange={setWhere} tabs={[['all', 'All'], ['here', 'On this computer'], ['online', 'Online']]} /></div>}
    {GROUPS.filter(([category]) => shown.some((p) => p.category === category)).map(([category, title]) => (
    <section key={category}>
      <h2 className="mb-2 font-semibold text-muted">{title}</h2>
      <ul className={CARDS}>{shown.filter((p) => p.category === category).flatMap(cards)}</ul>
    </section>
  ))}</>;
}

function Manual({ allowed, onAdd, onClose }: { allowed: Service[]; onAdd: (m: ModelEntry) => void; onClose: () => void }) {
  const [id, setId] = useState('');
  const [services, setServices] = useState<Service[]>(allowed.slice(0, 1));
  const [price, setPrice] = useState({ in: '', out: '' });
  const add = () => {
    const input = dollarsToMicro(price.in);
    onAdd({ id: id.trim(), services, manual: true, ...(input !== undefined && { price: { in: input, out: dollarsToMicro(price.out) ?? 0 } }) });
  };
  return (
    <Modal title="Add a model by hand" onClose={onClose}>
      <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); if (id.trim() && services.length) add(); }}>
        <Field label="Model" hint="Exactly as the provider writes it">{(f) => <Input id={f} autoFocus value={id} onChange={(e) => setId(e.target.value)} />}</Field>
        <div><p className="mb-1 font-medium">What it does</p><Abilities allowed={allowed} services={services} onChange={setServices} /></div>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Price in" hint="$ per million tokens, optional">{(f) => <Input id={f} inputMode="decimal" value={price.in} onChange={(e) => setPrice({ ...price, in: e.target.value })} />}</Field>
          <Field label="Price out">{(f) => <Input id={f} inputMode="decimal" value={price.out} onChange={(e) => setPrice({ ...price, out: e.target.value })} />}</Field>
        </div>
        <div className="flex justify-end gap-2"><Button onClick={onClose}>Cancel</Button><Button look="main" type="submit" disabled={!id.trim() || !services.length}>Add</Button></div>
      </form>
    </Modal>
  );
}

function Abilities({ allowed, services, onChange }: { allowed: Service[]; services: Service[]; onChange: (s: Service[]) => void }) {
  return (
    <span className="inline-flex flex-wrap gap-1">
      {allowed.map((s) => (
        <button key={s} type="button" aria-pressed={services.includes(s)} onClick={() => onChange(toggleService(services, s))}
          className={cx('rounded px-1.5 py-0.5 text-[12px]', services.includes(s) ? 'bg-accent-soft font-semibold text-accent' : 'text-muted hover:bg-raised')}>
          {SERVICE_LABELS[s]}
        </button>
      ))}
    </span>
  );
}

/** Makes it the one for pictures or for videos. */
function ComfyUse({ id, services }: { id: string; services: Service[] }) {
  const { all, reload } = useHub();
  const ability: Service = services.includes('video') ? 'video' : 'images';
  const uses = inUse(all.uses, ability);
  // Only one that is saved can be chosen.
  if (!all.providers.some((p) => p.models.some((m) => `${p.id}/${m.id}` === id))) return null;
  if (uses[0] === id) return <span className="text-[13px] font-semibold text-good">✓ In use</span>;
  return <Button className="!px-3 !py-1 text-[13px]" title={`Use it for ${SERVICE_LABELS[ability]}`} onClick={() => void api.useModel(ability, [id, ...uses.slice(1).filter((u) => u !== id)]).then(reload, () => {})}>Use</Button>;
}

function Editor({ provider, preset, another, onAdded, onAnother, onDone }:
  { provider: Provider | null; preset: Preset; /** One more on another computer. */ another: boolean; onAdded: (p: Provider) => void; onAnother: () => void; onDone: () => void }) {
  const { all, reload } = useHub();
  const [name, setName] = useState(provider?.name ?? (another ? `${shortName(preset)} 2` : preset.name.replace(' (OpenAI-compatible)', '')));
  const [place, setPlace] = useState(() => { const own = splitBaseUrl(provider?.base_url ?? preset.base_url); return another ? { ...own, address: '' } : own; });
  const [allowHttp, setAllowHttp] = useState(provider?.allow_key_over_http ?? false);
  const [key, setKey] = useState('');
  const [removeKey, setRemoveKey] = useState(false);
  const [deleting, setDeleting] = useState<string[] | null>(null);
  const [models, setModels] = useState<ModelEntry[]>(provider?.models ?? []);
  const [offered, setOffered] = useState<OfferedModel[] | null>(null);
  const [search, setSearch] = useState('');
  const [kinds, setKinds] = useState<Service[]>([]);
  const [dialog, setDialog] = useState<'manual' | 'delete' | null>(null);
  const [changing, setChanging] = useState('');
  const [state, setState] = useState<{ busy: '' | 'load' | 'save'; tone: 'good' | 'bad'; text: string }>({ busy: '', tone: 'good', text: '' });

  // Others are only asked: the Hub starts one, and knows its folders.
  const isComfy = preset.id === 'comfyui' && (provider ? provider.managed : !another);
  const own = preset.category === 'own';
  const mine = useComfy(isComfy, (p) => (p && !provider ? onAdded(p) : void reload()));
  const [side, setSide] = useSide(mine.view);
  const [tab, setTab] = useState<ComfyTab | 'connection' | 'now'>(provider && !provider.key_missing ? 'models' : isComfy ? 'setup' : 'connection');
  // Its models come from the disk by themselves. The same list again changes nothing.
  const has = isComfy ? JSON.stringify(mine.view?.models ?? []) : '';
  useEffect(() => { const list = has ? JSON.parse(has) as OfferedModel[] : []; if (list.length) setOffered(list); }, [has]);

  const allowed = useMemo(() => allowedServices(preset.services), [preset]);
  const joined = joinBaseUrl(place);
  // ComfyUI, Ollama and LM Studio get models while this page is open: they are saved already.
  const gets = (preset.id === 'ollama-local' || preset.id === 'lmstudio-local') && /\/\/(localhost|127\.0\.0\.1|\[::1\])[:/]/i.test(provider?.base_url ?? '');
  const comfy = isComfy || gets ? all.providers.find((p) => p.id === provider?.id)?.models : undefined;
  useEffect(() => { if (comfy) setModels((mine) => [...mine, ...comfy.filter((m) => !mine.some((x) => x.id === m.id))]); }, [comfy]);
  const { all: lines, shown, tabs: which, tab: which_ } = useSwitched(useMemo(() => modelLines(models, offered, allowed), [models, offered, allowed]), offered,
    (l) => l.id.toLowerCase().includes(search.trim().toLowerCase()) && kinds.every((k) => does(l).includes(k)));
  const change: KeyChange = key.trim() ? { action: 'replace', key } : removeKey ? { action: 'remove' } : { action: 'keep' };

  const draft = (list = models): ProviderDraft | null => {
    if (!joined.ok) {
      setState({ busy: '', tone: 'bad', text: joined.error === 'port' ? 'The port is a number from 1 to 65535' : 'Type the address of the server' });
      return null;
    }
    return { id: provider?.id ?? null, name, preset: preset.id, base_url: joined.url, models: list, allow_key_over_http: allowHttp };
  };
  const look = async () => {
    const d = draft();
    if (!d) return;
    setState({ busy: 'load', tone: 'good', text: '' });
    try {
      const list = await api.fetchModels(d, change);
      setOffered(list);
      const fresh = !provider && !models.length;
      if (fresh) setModels(list.filter((m) => m.recommended).map((m) => ({ id: m.id, services: m.services })));
      setState({ busy: '', tone: 'good', text: `It works: ${list.length === 1 ? '1 model' : `${list.length} models`}${fresh && list.length > 1 ? ', a few are on' : ''}.` });
    } catch (e) { setState({ busy: '', tone: 'bad', text: api.errorText(e) }); }
  };
  // All it has, without a press: those that are off are not saved here, so they have to be asked for.
  const [quiet, setQuiet] = useState<'' | 'asking' | 'failed'>('');
  const first = useRef(() => {});
  first.current = () => {
    const d = provider && !provider.key_missing && !isComfy ? draft() : null;
    if (!d) return;
    setQuiet('asking');
    void api.fetchModels(d, { action: 'keep' }).then((list) => { setOffered((now) => now ?? list); setQuiet(''); }, () => setQuiet('failed'));
  };
  useEffect(() => first.current(), []);
  const save = async () => {
    const d = draft();
    if (!d) return;
    setState({ busy: 'save', tone: 'good', text: '' });
    try {
      await api.saveProvider(d, change);
      await reload();
      onDone();
    } catch (e) { setState({ busy: '', tone: 'bad', text: api.errorText(e) }); }
  };
  const put = (m: ModelEntry) => setModels((all) => (all.some((x) => x.id === m.id) ? all.map((x) => (x.id === m.id ? m : x)) : [...all, m]));
  const entry = (l: ModelEntry): ModelEntry => ({ id: l.id, services: l.services, ...(l.off?.length && { off: l.off }), ...(l.price && { price: l.price }), ...(l.manual && { manual: true }), ...(l.privacy && { privacy: l.privacy }) });
  const unofficial = preset.category === 'unofficial';
  const fixed = preset.category === 'cloud' || unofficial;

  const connection = (
      <Card>
        <div className="grid grid-cols-2 gap-4">
          <Field label="Name">{(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}</Field>
          {!unofficial && !own && <Field label={preset.key_optional ? 'API key (if it needs one)' : 'API key'}
            hint={<>{provider?.has_key && !key && (removeKey ? 'The key goes away when you save. ' : `Saved: ${provider.key_hint} `)}
              {provider?.has_key && preset.key_optional && <Button look="quiet" className="!px-1 !py-0" onClick={() => setRemoveKey(!removeKey)}>{removeKey ? 'Keep it' : 'Remove it'}</Button>}
              {preset.key_url && <Link url={preset.key_url}>Get a key</Link>}</>}>
            {(id) => <Input id={id} type="password" value={key} placeholder={provider?.has_key ? 'Paste to replace' : ''} onChange={(e) => setKey(e.target.value)} />}
          </Field>}
        </div>
        {!own && <details className="mt-3" open={!fixed}>
          <summary className="cursor-pointer text-muted">Address</summary>
          <div className="mt-2 grid grid-cols-[1fr_110px_160px] gap-3">
            <Field label="Address" hint={another ? 'Such as 192.168.1.20, or the name of the computer' : preset.address_hint && `Such as ${preset.address_hint}`}>{(id) => (
              <Input id={id} value={place.address} onChange={(e) => setPlace({ ...place, address: e.target.value })}
                onBlur={() => { if (/:\d+|\/\/[^/]+\/./.test(place.address)) { const s = splitBaseUrl(place.address.includes('://') ? place.address : `http://${place.address}`); if (s.address) setPlace({ address: s.address, port: s.port || place.port, path: s.path || place.path }); } }} />
            )}</Field>
            <Field label="Port">{(id) => <Input id={id} inputMode="numeric" value={place.port} onChange={(e) => setPlace({ ...place, port: e.target.value })} />}</Field>
            <Field label="Path">{(id) => <Input id={id} value={place.path} onChange={(e) => setPlace({ ...place, path: e.target.value })} />}</Field>
          </div>
        </details>}
        {joined.ok && isHttpRemote(joined.url) && (
          <div className="mt-3 flex items-center gap-3">
            <Toggle label="Send the key over my home network" on={allowHttp} onChange={setAllowHttp} />
            <span>Send the key over my home network <span className="text-muted">(this address is not encrypted)</span></span>
          </div>
        )}
      </Card>
  );
  const whatIs = (id: string) => (isComfy ? comfyModel(mine.view, id) : null);
  const picked = usePicked(isComfy ? shown.filter((l) => !l.id.startsWith('workflow/')).map((l) => l.id) : []);
  const every = (ids: string[], on: boolean) => setModels((all) => on ? [...all, ...lines.filter((l) => ids.includes(l.id) && !all.some((m) => m.id === l.id)).map(entry)] : all.filter((m) => !ids.includes(m.id)));
  const has_ = allowed.filter((k) => lines.some((l) => does(l).includes(k)));
  const price = (l: ModelLine) => l.price ?? l.catalogPrice ?? (l.free ? { in: 0, out: 0 } : null);
  const costs = lines.some((l) => l.price ?? l.catalogPrice);
  const columns: Column<ModelLine>[] = [
    { id: 'on', title: 'In the Hub', className: 'w-24', cell: (l) => <Toggle label={l.id} on={l.on} onChange={(on) => every([l.id], on)} /> },
    { id: 'name', title: 'Model', by: (l) => (whatIs(l.id)?.name ?? l.id).toLowerCase(), cell: (l) => (
      <span className="block min-w-0" title={l.id}>
        <span className={cx('block truncate', whatIs(l.id) && 'font-semibold')}>{whatIs(l.id)?.name ?? l.id}</span>
        {whatIs(l.id) && <span className="block truncate text-[13px] text-muted">{whatIs(l.id)!.about}</span>}
        {whatIs(l.id) && <span className="block truncate text-[12px] text-muted/70">{l.id}</span>}
        <span className="flex flex-wrap gap-x-2 text-[12px]">
          {l.free && <span className="text-good">free</span>}
          {l.privacy && <span className={l.privacy === 'anonymized' ? 'text-muted' : 'text-good'} title={PRIVACY[l.privacy][1]}>{PRIVACY[l.privacy][0]}</span>}
          {l.manual && <span className="text-muted">by hand</span>}
          {l.on && !l.services.length && <span className="text-muted" title="Switched off under Models in use">programs do not see it</span>}
          {offered && !l.listed && !l.manual && <span className="text-warn">{isComfy ? 'not in this ComfyUI' : 'not in the list any more'}</span>}
        </span>
      </span>) },
    { id: 'does', title: 'What it does', by: (l) => does(l).join(' '), className: costs ? 'w-1/4 @max-[700px]:hidden' : 'w-1/3', cell: (l) => (changing === l.id && l.on
      ? <Abilities allowed={allowed} services={does(l)} onChange={(services) => services.length && put(doing(entry(l), services))} /> : <Chips services={does(l)} />) },
    ...(costs ? [
      { id: 'in', title: '$ in', by: (l) => price(l)?.in, right: true, className: 'w-20', cell: (l) => (price(l) ? perMillion(price(l)!.in) : <span className="text-muted">–</span>) },
      { id: 'out', title: '$ out', by: (l) => price(l)?.out, right: true, className: 'w-20', cell: (l) => (price(l) ? perMillion(price(l)!.out) : <span className="text-muted">–</span>) },
    ] satisfies Column<ModelLine>[] : []),
    ...(allowed.length > 1 || isComfy ? [{ id: 'more', title: 'Actions', quiet: true, right: true, className: isComfy ? 'w-48' : 'w-20', cell: (l) => (
      <span className="inline-flex flex-wrap justify-end gap-1">
        {isComfy && provider && <ComfyUse id={`${provider.id}/${l.id}`} services={does(l)} />}
        {allowed.length > 1 && <Button look="quiet" className={cx('!px-1.5 !py-0 text-[13px]', !l.on && 'invisible')} aria-label={`Change what ${l.id} does`} onClick={() => setChanging(changing === l.id ? '' : l.id)}>{changing === l.id ? 'Done' : 'Change'}</Button>}
        {isComfy && !!mine.view?.folder && !l.id.startsWith('workflow/') && <Button look="quiet" className="!px-1.5 !py-0 text-[13px]" aria-label={`Delete ${l.id} from the disk`} onClick={() => setDeleting([l.id])}>Delete</Button>}
      </span>) }] satisfies Column<ModelLine>[] : []),
  ];
  const list = (
      <Card title={`Models (${models.length} on)`} side={<>
        {!offered && quiet && !state.busy && <span role="status" className={cx('text-[13px]', quiet === 'failed' ? 'text-warn' : 'text-muted')}>{quiet === 'asking' ? 'Looking for all its models…' : '! It does not answer, so only those you added are here.'}</span>}
        <Button onClick={() => setDialog('manual')}>Add by hand</Button>
        {!mine.view?.models.length && <Button look={offered || quiet === 'asking' ? 'plain' : 'main'} busy={state.busy === 'load'} disabled={!!state.busy} onClick={() => void look()}>{offered || quiet ? 'Load again' : 'Test and load models'}</Button>}
      </>}>
        {isComfy && <p className="-mt-2 mb-4 text-muted">These are on your disk. A switch that is on means the Hub has the model; nothing is loaded by it. Which one makes your pictures and videos is chosen with Use.</p>}
        {lines.length > 0 && <>
          <div className="mb-3 flex flex-wrap items-center gap-2">
            {which}
            <Input aria-label="Search models" placeholder="Search" className="!w-auto min-w-40 flex-1" value={search} onChange={(e) => setSearch(e.target.value)} />
            <AllSwitches rows={shown} onSwitch={every} />
            {isComfy && !!mine.view?.folder && <Button disabled={!picked.list.length} onClick={() => setDeleting(picked.list)}>Delete selected{picked.list.length > 0 && ` (${picked.list.length})`}</Button>}
          </div>
          {has_.length > 1 && <div className="mb-3"><Filters label="What a model has to do" value={kinds} onChange={setKinds}
            options={has_.map((k) => ({ id: k, name: SERVICE_LABELS[k], count: lines.filter((l) => does(l).includes(k)).length, title: `Only those that do ${SERVICE_LABELS[k]}. Press more than one for models that do all of them.` }))} /></div>}
        </>}
        {!lines.length && <p className="text-muted">Load the models of this provider, then turn on those you want in the Hub.</p>}
        {!isComfy && lines.length > 0 && <p className="-mt-1 mb-3 text-[13px] text-muted">Those that are on come under Models in use. There you choose which of them the Playground and your programs see.</p>}
        {isComfy && !!mine.view?.missing.length && <p className="mb-2 text-[13px] text-warn">! {mine.view.missing.map(([id, name]) => `${id} also needs ${name}`).join('; ')}.</p>}
        {lines.length > 0 && <DataTable id={`models-${isComfy ? 'comfy' : 'all'}`} label="Models" rows={shown} columns={columns} keyOf={(l) => l.id} of={`${which_} ${kinds} ${search}`} {...(isComfy && !!mine.view?.folder && { picked })} empty="Nothing here. Look under another tab, or press fewer filters." />}
        {lines.some((l) => l.price ?? l.catalogPrice) && <p className="mt-2 text-[13px] text-muted">Prices are in $ per million tokens, in and out, and approximate. {preset.pricing_url && <Link url={preset.pricing_url}>Prices of the provider</Link>}</p>}
      </Card>
  );
  const remove = (
    <>
      {provider && <div className="flex gap-2"><Button look="danger" onClick={() => setDialog('delete')}>Delete {provider.name}</Button>
        {(preset.category === 'cloud' || preset.category === 'local') && <Button look="quiet" onClick={onAnother}>Add another {shortName(preset)}, with its own key or address</Button>}</div>}
    </>
  );
  const title = provider?.name ?? (another ? `Add another ${shortName(preset)}` : `Add ${preset.name}`);
  if (isComfy && !mine.view) {
    return (
      <Screen title={title} about={preset.description} side={<Button onClick={onDone}>Back</Button>}>
        {mine.error ? <Note tone="bad" side={<Button onClick={() => { mine.setError(''); void mine.look(); }}>Look again</Button>}>{mine.error}</Note> : <Loading steps={COMFY_STEPS} found={mine.found} />}
      </Screen>
    );
  }
  const tabs = isComfy ? comfyTabs(mine.view!, models.length)
    : [{ id: 'models' as const, title: 'Models', icon: Layers, count: models.length }, ...(gets ? [{ id: 'get' as const, title: 'Get models', icon: DownloadIcon }] : []), { id: 'connection' as const, title: 'Connection', icon: Settings2 }];
  return (
    <Screen title={title} about={another ? 'One more, with its own models. All that you add work at the same time.' : preset.description}
      side={<>{isComfy && <ComfySwitch comfy={mine} side={side} onSide={(s) => { setSide(s); setTab('setup'); }} />}<Button onClick={onDone}>Back</Button>{(!own || provider) && <Button look="main" busy={state.busy === 'save'} disabled={!!state.busy} onClick={() => void save()}>Save</Button>}</>}>
      {isComfy && <ComfyError comfy={mine} />}
      {state.text && <Toast tone={state.tone} onClose={() => setState({ ...state, text: '' })}>{state.text}</Toast>}
      {another && ELSEWHERE[preset.id] && <Note>{ELSEWHERE[preset.id]} Then write its address below, such as 192.168.1.20. Its firewall must let the port through.</Note>}
      {preset.warning && <Note tone="warn">{preset.warning}</Note>}
      {!provider && preset.id === 'openrouter' && <NoKeyYet onAdded={onAdded} />}
      {own ? <>
        <SpeechHere engine={preset.id} name={preset.name} {...(!provider && { onAdd: async () => { const made = await api.quickAdd(preset.id, ''); await reload(); return made; }, onAdded })} />
        {provider?.preset === 'moss' && <OwnVoices />}
        {provider?.models[0] && !['parakeet', 'whisper', 'cohere-nano'].includes(preset.id) && <EngineVoices engine={preset.id} model={`${provider.id}/${provider.models[0].id}`} />}
        {provider && <>{connection}{list}{remove}</>}
      </> : isComfy || provider ? (
        <Tabs label={title} open={tab} onOpen={setTab} tabs={tabs}>
          <div className="flex flex-col gap-4 pt-3">
            {tab === 'models' && <>{isComfy && <LeftOver models={mine.view!.models.length} />}{list}</>}
            {tab === 'connection' && <>{connection}{remove}</>}
            {tab === 'setup' && <><ComfySetup comfy={mine} side={side} />{connection}{remove}</>}
            {tab === 'ready' && <GetWorkflows folder={!!mine.view!.folder} onDone={() => void mine.run('', async () => {})} />}
            {tab === 'packs' && <Packs sets={mine.view!.sets} folder={!!mine.view!.folder} onDone={() => { void mine.look(); void reload(); }} />}
            {tab === 'loras' && <Loras using={inUse(all.uses, 'images')[0] ?? ''} />}
            {tab === 'getloras' && <GetLoras using={inUse(all.uses, 'images')[0] ?? ''} onMine={() => setTab('loras')} />}
            {tab === 'get' && (gets ? <GetModels engine={preset.id} name={preset.id === 'ollama-local' ? 'Ollama' : 'LM Studio'} here={[...(offered ?? []), ...models].map((m) => m.id)} onDone={async () => { await reload(); setOffered(null); first.current(); }} /> : <ComfyGet comfy={mine} />)}
            {(tab === 'image' || tab === 'video') && <ComfyFlows key={tab} comfy={mine} video={tab === 'video'} />}
            {tab === 'saved' && <ComfySaved comfy={mine} />}
          </div>
        </Tabs>
      ) : <>{connection}{list}</>}
      {deleting && <DeleteModel ids={deleting} name={deleting.length > 1 ? `${deleting.length} models` : whatIs(deleting[0]!)?.name ?? deleting[0]!} onClose={() => setDeleting(null)} onDone={() => { setModels((all) => all.filter((m) => !deleting.includes(m.id))); picked.clear(); void mine.look(); void reload(); void look(); }} />}
      {dialog === 'manual' && <Manual allowed={allowed} onClose={() => setDialog(null)} onAdd={(m) => { put(m); setDialog(null); }} />}
      {dialog === 'delete' && provider && (
        <Confirm title={`Delete ${provider.name}?`} text="Its key and its model choices are deleted here. Your account with the provider stays." action="Delete"
          onClose={() => setDialog(null)} onConfirm={async () => { await api.deleteProvider(provider.id); await reload(); onDone(); }} />
      )}
    </Screen>
  );
}

/** `wanted`: the page that sent the user here needs this. */
/** How private a model is, as its provider says it. */
const PRIVACY = {
  tee: ['private, sealed', 'It runs in a sealed part of the server (TEE), which its owner cannot look into. The provider says so.'],
  private: ['private', 'The provider says that it keeps nothing of what you send.'],
  anonymized: ['anonymized', 'The provider hides who you are, but the maker of the model gets the words and may keep them.'],
} as const;

export default function Providers({ wanted, chosen }: { wanted: Service | null; chosen?: string }) {
  const { all, presets, reload } = useHub();
  const [tab, setTab] = useState<Service | 'yours' | 'key' | 'loras'>(wanted ?? (all.providers.length ? 'yours' : 'chat'));
  const [open, setOpen] = useState<{ provider: Provider | null; preset: Preset; another?: boolean } | null>(() => { const preset = presets.find((p) => p.id === chosen); return preset ? { provider: null, preset } : null; });
  const presetOf = (id: string) => presets.find((p) => p.id === id) ?? presets.find((p) => p.id === (id.startsWith('ollama') ? 'ollama-local' : id.startsWith('lmstudio') ? 'lmstudio-local' : 'custom'))!;
  const look = (provider: Provider) => setOpen({ provider, preset: presetOf(provider.preset) });
  const added = (provider: Provider) => { void reload(); look(provider); };
  if (open) return <Editor onAdded={added} key={open.provider?.id ?? `new${open.another ?? ''}`} provider={open.provider} preset={open.preset} another={!!open.another} onAnother={() => setOpen({ provider: null, preset: open.preset, another: open.preset.category === 'local' })} onDone={() => setOpen(null)} />;
  return (
    <Screen title="Providers" about="Where your models come from: online accounts, and programs on your own computers.">
      <Tabs label="What do you need?" open={tab} onOpen={setTab}
        tabs={[{ id: 'yours', title: 'Yours', icon: Blocks, count: all.providers.length }, { id: 'key', title: 'BYOK', icon: KeyRound }, ...KINDS.map((s) => ({ id: s, title: SERVICE_LABELS[s], icon: ABILITY_ICONS[s] })), { id: 'loras', title: 'LoRAs', icon: Blend }]}>
        {tab === 'loras' ? <div className="flex flex-col gap-4"><HuggingFaceCard /><CivitaiCard /></div> : tab === 'yours' ? (all.providers.length > 0
          ? <div className="flex flex-col gap-6 pt-3">{byUse(all.providers, presetOf).map(([title, list]) => (
            <section key={title}>
              <h2 className="mb-2 font-semibold text-muted">{title}</h2>
              <ul className={CARDS}>{list.map((p) => <li key={p.id}><Added provider={p} onOpen={() => look(p)} /></li>)}</ul>
            </section>))}</div>
          : <p className="text-muted">None yet. Bring your own key under BYOK, or look under what you need.</p>)
          : tab === 'key' ? <>
            <p className="mb-4 text-muted">Bring your own key: from an account you have with a provider. It is kept in the key store of your system.</p>
            <div className="grid gap-3 min-[1200px]:grid-cols-2"><ByKey onAdded={added} /><NoKeyYet onAdded={added} /></div>
          </>
            : <div className="flex flex-col gap-6"><Offered able={tab} presetOf={presetOf} onOpen={look} onChoose={(preset, another) => setOpen({ provider: null, preset, another })} /></div>}
      </Tabs>
    </Screen>
  );
}
