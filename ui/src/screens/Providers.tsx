import { useCallback, useEffect, useMemo, useState } from 'react';
import * as api from '../api.ts';
import Comfy from '../Comfy.tsx';
import EngineLive from '../EngineLive.tsx';
import { isHttpRemote, joinBaseUrl, splitBaseUrl } from '../endpoint.ts';
import { allowedServices, dollarsToMicro, modelLines, perMillion, presetForKey, SERVICE_LABELS, toggleService } from '../logic.ts';
import { ABILITY_ICONS } from '../icons.tsx';
import SignIn from '../SignIn.tsx';
import { useHub } from '../state.tsx';
import { SpeechHere } from '../SpeechHere.tsx';
import type { KeyChange, ModelEntry, OfferedModel, Preset, Provider, ProviderDraft, Service } from '../types.ts';
import { Button, Card, Chips, Confirm, cx, Field, Input, Link, Mark, Modal, Note, Screen, Select, Toggle } from '../ui.tsx';

const GROUPS: [Preset['category'], string][] = [
  ['local', 'On your own computers'], ['own', 'Voices and hearing on this computer'], ['cloud', 'Online accounts'], ['custom', 'Anything else'],
  ['unofficial', 'Free voices, no account, unofficial'],
];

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
          <Field label="Paste an API key" hint={found ? `Recognised: ${found.name}` : key.trim() ? 'Not recognised by its beginning. Choose the provider below.' : 'or choose a provider below'}>
            {(id) => <Input id={id} type="password" value={key} onChange={(e) => setKey(e.target.value)} />}
          </Field>
        </div>
        <Button look="main" type="submit" className="mb-[26px]" busy={state.busy} disabled={!found}>Add {found?.name}</Button>
      </form>
      {state.error && <Note tone="bad">{state.error}</Note>}
    </div>
  );
}

const Kind = ({ of }: { of: Service }) => { const Icon = ABILITY_ICONS[of]; return <Icon size={15} aria-hidden />; };

const CARDS = 'grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-3';

/** All that can be added. Asked for one ability, the ones made for it come first. */
function Offered({ able, onChoose, onAdded }: { able: Service | null; onChoose: (p: Preset) => void; onAdded: (p: Provider) => void }) {
  const { all, presets } = useHub();
  const shown = presets.filter((p) => !able || p.services.includes(able));
  if (able) shown.sort((a, b) => a.services.length - b.services.length);
  return (
    <section>
      <h2 className="mb-2 text-[17px] font-semibold">Add a provider{able && ` for ${SERVICE_LABELS[able]}`}</h2>
      {!able && <div className="mb-4 grid gap-3 min-[1200px]:grid-cols-2"><ByKey onAdded={onAdded} /><NoKeyYet onAdded={onAdded} /></div>}
      {GROUPS.filter(([category]) => shown.some((p) => p.category === category)).map(([category, title]) => (
        <div key={category} className="mb-4">
          <h3 className="mb-2 font-semibold text-muted">{title}</h3>
          <div className={CARDS}>
            {shown.filter((p) => p.category === category).map((p) => (
              <button key={p.id} type="button" onClick={() => onChoose(p)} className="flex items-start gap-3 rounded-2xl border border-line bg-panel p-5 text-left hover:border-accent">
                <Mark name={p.name} />
                <span className="min-w-0 flex-1"><b>{p.name}</b>{all.providers.some((have) => have.preset === p.id) && <span className="ml-2 text-[13px] text-good">✓ Added</span>}
                  <span className="block text-[13px] text-muted">{p.description}</span><span className="mt-1 block"><Chips services={p.services} /></span></span>
              </button>
            ))}
          </div>
        </div>
      ))}
    </section>
  );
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

const SHOWN = 100;

function Editor({ provider, preset, onAdded, onDone }:
  { provider: Provider | null; preset: Preset; onAdded: (p: Provider) => void; onDone: () => void }) {
  const { all, reload } = useHub();
  const live = useCallback((after: number | null) => api.engineLive(provider?.id ?? '', after), [provider?.id]);
  const [name, setName] = useState(provider?.name ?? preset.name.replace(' (OpenAI-compatible)', ''));
  const [place, setPlace] = useState(splitBaseUrl(provider?.base_url ?? preset.base_url));
  const [allowHttp, setAllowHttp] = useState(provider?.allow_key_over_http ?? false);
  const [key, setKey] = useState('');
  const [removeKey, setRemoveKey] = useState(false);
  const [models, setModels] = useState<ModelEntry[]>(provider?.models ?? []);
  const [offered, setOffered] = useState<OfferedModel[] | null>(null);
  const [search, setSearch] = useState('');
  const [kind, setKind] = useState<Service | ''>('');
  const [dialog, setDialog] = useState<'manual' | 'delete' | null>(null);
  const [changing, setChanging] = useState('');
  const [state, setState] = useState<{ busy: '' | 'load' | 'save'; tone: 'good' | 'bad'; text: string }>({ busy: '', tone: 'good', text: '' });

  const allowed = useMemo(() => allowedServices(preset.services), [preset]);
  const joined = joinBaseUrl(place);
  // ComfyUI gets models while this page is open: they are saved already.
  const comfy = preset.id === 'comfyui' ? all.providers.find((p) => p.id === provider?.id)?.models : undefined;
  useEffect(() => { if (comfy) setModels((mine) => [...mine, ...comfy.filter((m) => !mine.some((x) => x.id === m.id))]); }, [comfy]);
  const lines = useMemo(() => modelLines(models, offered, allowed), [models, offered, allowed]);
  const shown = lines.filter((l) => l.id.toLowerCase().includes(search.trim().toLowerCase()) && (!kind || l.services.includes(kind)));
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
      setState({ busy: '', tone: 'good', text: `It works: ${list.length} models${fresh ? ', a few are on' : ''}.` });
    } catch (e) { setState({ busy: '', tone: 'bad', text: api.errorText(e) }); }
  };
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
  const entry = (l: ModelEntry): ModelEntry => ({ id: l.id, services: l.services, ...(l.price && { price: l.price }), ...(l.manual && { manual: true }) });
  const unofficial = preset.category === 'unofficial';
  const own = preset.category === 'own';
  const fixed = preset.category === 'cloud' || unofficial;

  return (
    <Screen title={provider?.name ?? `Add ${preset.name}`} about={preset.description}
      side={<><Button onClick={onDone}>Back</Button>{(!own || provider) && <Button look="main" busy={state.busy === 'save'} disabled={!!state.busy} onClick={() => void save()}>Save</Button>}</>}>
      {preset.id === 'comfyui' && <Comfy onUsed={(p) => (p && !provider ? onAdded(p) : void reload())} />}
      {own && <SpeechHere engine={preset.id} name={preset.name} {...(!provider && { onAdd: async () => onAdded(await api.quickAdd(preset.id, '')) })} />}
      {provider?.preset === 'basalt' && <EngineLive name={provider.name} look={live} />}
      {state.text && <Note tone={state.tone}>{state.text}</Note>}
      {preset.warning && <Note tone="warn">{preset.warning}</Note>}
      {!provider && preset.id === 'openrouter' && <NoKeyYet onAdded={onAdded} />}
      {(!own || provider) && <>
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
            <Field label="Address" hint={preset.address_hint && `Such as ${preset.address_hint}`}>{(id) => (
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
      <Card title={`Models (${models.length} on)`} side={<>
        <Button onClick={() => setDialog('manual')}>Add by hand</Button>
        <Button look={offered ? 'plain' : 'main'} busy={state.busy === 'load'} disabled={!!state.busy} onClick={() => void look()}>{offered ? 'Load again' : 'Test and load models'}</Button>
      </>}>
        {lines.length > 0 && (
          <div className="mb-2 flex gap-2">
            <Input aria-label="Search models" placeholder="Search" value={search} onChange={(e) => setSearch(e.target.value)} />
            <Select aria-label="Kind" className="!w-44" value={kind} onChange={(e) => setKind(e.target.value as Service | '')}>
              <option value="">Every kind</option>{allowed.map((s) => <option key={s} value={s}>{SERVICE_LABELS[s]}</option>)}
            </Select>
          </div>
        )}
        {!lines.length && <p className="text-muted">Load the models of this provider, then turn on those your programs may use.</p>}
        <ul>
          {shown.slice(0, SHOWN).map((l) => (
            <li key={l.id} className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line py-1.5">
              <Toggle label={l.id} on={l.on} onChange={(on) => (on ? put(entry(l)) : setModels((all) => all.filter((m) => m.id !== l.id)))} />
              <span className="min-w-[200px] flex-1 truncate" title={l.id}>{l.id}{l.free && <span className="ml-2 text-[12px] text-good">free</span>}
                {l.manual && <span className="ml-2 text-[12px] text-muted">by hand</span>}
                {offered && !l.listed && !l.manual && <span className="ml-2 text-[12px] text-warn">not in the list any more</span>}</span>
              {changing === l.id && l.on
                ? <Abilities allowed={allowed} services={l.services} onChange={(services) => services.length && put({ ...entry(l), services })} />
                : <Chips services={l.services} />}
              {l.on && allowed.length > 1 && <Button look="quiet" className="!px-1.5 !py-0 text-[13px]" aria-label={`Change what ${l.id} does`} onClick={() => setChanging(changing === l.id ? '' : l.id)}>{changing === l.id ? 'Done' : 'Change'}</Button>}
              <span className="w-28 text-right text-[12px] text-muted tabular-nums">{(l.price ?? l.catalogPrice) ? `${perMillion((l.price ?? l.catalogPrice)!.in)} / ${perMillion((l.price ?? l.catalogPrice)!.out)}` : ''}</span>
            </li>
          ))}
        </ul>
        {shown.length > SHOWN && <p className="border-t border-line pt-2 text-muted">{shown.length - SHOWN} more. Search to find them.</p>}
        {lines.length > 0 && <p className="mt-2 text-[13px] text-muted">Prices are in $ per million tokens, in and out, and approximate. {preset.pricing_url && <Link url={preset.pricing_url}>Prices of the provider</Link>}</p>}
      </Card>
      </>}
      {provider && <div><Button look="danger" onClick={() => setDialog('delete')}>Delete {provider.name}</Button></div>}
      {dialog === 'manual' && <Manual allowed={allowed} onClose={() => setDialog(null)} onAdd={(m) => { put(m); setDialog(null); }} />}
      {dialog === 'delete' && provider && (
        <Confirm title={`Delete ${provider.name}?`} text="Its key and its model choices are deleted here. Your account with the provider stays." action="Delete"
          onClose={() => setDialog(null)} onConfirm={async () => { await api.deleteProvider(provider.id); await reload(); onDone(); }} />
      )}
    </Screen>
  );
}

/** `wanted`: the page that sent the user here needs this. */
export default function Providers({ wanted, chosen }: { wanted: Service | null; chosen?: string }) {
  const { all, presets, reload } = useHub();
  const [able, setAble] = useState(wanted);
  const [open, setOpen] = useState<{ provider: Provider | null; preset: Preset } | null>(() => { const preset = presets.find((p) => p.id === chosen); return preset ? { provider: null, preset } : null; });
  const presetOf = (id: string) => presets.find((p) => p.id === id) ?? presets.find((p) => p.id === (id.startsWith('ollama') ? 'ollama-local' : id.startsWith('lmstudio') ? 'lmstudio-local' : 'custom'))!;
  const added = (provider: Provider) => { void reload(); setOpen({ provider, preset: presetOf(provider.preset) }); };
  if (open) return <Editor onAdded={added} key={open.provider?.id ?? 'new'} provider={open.provider} preset={open.preset} onDone={() => setOpen(null)} />;
  const yours = all.providers.filter((p) => !able || p.models.some((m) => m.services.includes(able)));
  return (
    <Screen title="Providers" about="Where your models come from: online accounts, and programs on your own computers.">
      <div role="group" aria-label="What do you need?" className="sticky top-0 z-10 -mx-8 flex flex-wrap items-center gap-2 border-b border-line bg-bg px-8 py-3">
        {[null, ...KINDS].map((s) => (
          <button key={s ?? 'all'} type="button" aria-pressed={able === s} onClick={() => setAble(s)}
            className={cx('inline-flex items-center gap-2 rounded-full border px-3.5 py-1.5 text-[13px] transition', able === s ? 'border-accent bg-accent-soft font-semibold text-accent' : 'border-line bg-panel text-muted hover:border-muted hover:text-ink')}>{s && <Kind of={s} />}{s ? SERVICE_LABELS[s] : 'Everything'}</button>
        ))}
      </div>
      <section>
        <h2 className="mb-2 text-[17px] font-semibold">Yours</h2>
        {!yours.length && <p className="text-muted">{able ? `None of yours does ${SERVICE_LABELS[able]} yet.` : 'None yet.'} Choose one below.</p>}
        <div className={CARDS}>
          {yours.map((p) => {
            const trouble = all.troubles.find((t) => t.model.startsWith(`${p.id}/`));
            const kinds = allowedServices([...new Set(p.models.flatMap((m) => m.services))]).filter((s) => p.models.some((m) => m.services.includes(s)));
            return (
              <button key={p.id} type="button" onClick={() => setOpen({ provider: p, preset: presetOf(p.preset) })} className="flex items-start gap-3 rounded-2xl border border-line bg-panel p-5 text-left hover:border-accent">
                <Mark name={p.name} />
                <span className="min-w-0 flex-1">
                  <b>{p.name}</b> <span className="text-muted">· {p.models.length} on · {p.local ? 'local' : 'online'}</span>
                  <span className="block truncate text-[13px] text-muted">{p.base_url}{p.key_hint && ` · ${p.key_hint}`}</span>
                  <span className="mt-1 block"><Chips services={kinds} /></span>
                  {p.key_missing && <span className="mt-1 block text-[13px] text-warn">! Paste its key again</span>}
                  {trouble && <span className="mt-1 block text-[13px] text-warn">! {trouble.message}</span>}
                </span>
              </button>
            );
          })}
        </div>
      </section>
      <Offered able={able} onAdded={added} onChoose={(preset) => setOpen({ provider: null, preset })} />
    </Screen>
  );
}
