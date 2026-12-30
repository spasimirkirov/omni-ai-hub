import { useEffect, useState } from 'react';
import * as api from '../api.ts';
import Connect from '../Connect.tsx';
import { choices, count, money, seconds, SERVICE_LABELS } from '../logic.ts';
import { useHub } from '../state.tsx';
import type { Provider, Row } from '../types.ts';
import { Button, Card, Copy, ModelSelect, Note, Screen, Select } from '../ui.tsx';

export function appName(apps: { id: string; name: string }[], id: string): string {
  return apps.find((a) => a.id === id)?.name ?? { playground: 'Playground', 'pal-engine': 'Pal Engine' }[id] ?? id;
}

const clock = (at: number) => {
  const when = new Date(at);
  const time = when.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
  return when.toDateString() === new Date().toDateString() ? time : `${when.toLocaleDateString('en-US', { month: 'short', day: 'numeric' })}, ${time}`;
};

export function Requests({ rows }: { rows: Row[] }) {
  const { all } = useHub();
  return (
    <div className="overflow-auto">
      <table className="w-full text-left text-[13px]">
        <thead className="text-muted">
          <tr>{['Time', 'App', 'Model', 'Kind', 'Tokens in / out', 'Took', 'Cost'].map((h) => <th key={h} className="py-1 pr-3 font-medium whitespace-nowrap">{h}</th>)}</tr>
        </thead>
        <tbody>
          {rows.map((r, i) => (
            <tr key={`${r.at}-${i}`} className="border-t border-line">
              <td className="py-1.5 pr-3 whitespace-nowrap text-muted">{clock(r.at)}</td>
              <td className="pr-3 whitespace-nowrap">{appName(all.apps, r.app)}</td>
              <td className="max-w-[260px] truncate pr-3" title={`${r.provider}/${r.model}`}>{r.alias && <b>{r.alias} → </b>}{r.provider}/{r.model}</td>
              <td className="pr-3">{SERVICE_LABELS[r.kind] ?? r.kind}</td>
              <td className="pr-3 whitespace-nowrap tabular-nums">{r.units !== null && r.input === null ? `${count(r.units)} ${r.units === 1 ? r.unit?.replace(/s$/, '') : r.unit}` : `${count(r.input)} / ${count(r.output)}`}</td>
              <td className="pr-3 whitespace-nowrap tabular-nums">{seconds(r.total_ms)}</td>
              <td className="whitespace-nowrap tabular-nums">{r.error ? <span className="text-bad">✕ {r.error.replaceAll('_', ' ')}</span> : money(r.cost_nano)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** A program asked for a model that is not here: turn it on, or let another answer to its name. */
function Unknown({ model, app }: { model: string; app: string }) {
  const { all, reload } = useHub();
  const owner = all.providers.find((p) => model.startsWith(`${p.id}/`));
  const [target, setTarget] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const run = (job: Promise<unknown>) => job.then(reload, (e) => setError(api.errorText(e)));
  const turnOn = async (p: Provider) => {
    const id = model.slice(p.id.length + 1);
    const draft = { id: p.id, name: p.name, preset: p.preset, base_url: p.base_url, models: p.models, allow_key_over_http: p.allow_key_over_http };
    const offered = (await api.fetchModels(draft, { action: 'keep' })).find((m) => m.id === id);
    if (!offered) throw new Error(`${p.name} does not offer ${id} to your account.`);
    const services = [...new Set([...(p.models.find((m) => m.id === id)?.services ?? []), ...offered.services])];
    await api.saveProvider({ ...draft, models: [...p.models.filter((m) => m.id !== id), { ...p.models.find((m) => m.id === id), id, services }] }, { action: 'keep' });
    await api.forgetUnknown(model);
  };
  if (owner) {
    return (
      <Note tone="warn" side={<>
        <Button look="main" busy={busy} onClick={() => { setBusy(true); setError(''); void run(turnOn(owner)).then(() => setBusy(false)); }}>Turn it on</Button>
        <Button onClick={() => void run(api.forgetUnknown(model))}>Ignore</Button>
      </>}>
        <p>{appName(all.apps, app)} asked for <b>{model}</b>, which is not on in {owner.name}.</p>
        {error && <p className="mt-1 text-bad">{error}</p>}
      </Note>
    );
  }
  return (
    <Note tone="warn" side={<>
      <Button look="main" disabled={!target} onClick={() => void run(api.saveAlias(null, { name: model, spread: false, targets: [{ model: target, weight: 1 }] }))}>Use it</Button>
      <Button onClick={() => void run(api.forgetUnknown(model))}>Ignore</Button>
    </>}>
      <p>{appName(all.apps, app)} asked for <b>{model}</b>, which is not here. Which model should answer to this name?</p>
      <div className="mt-1.5 max-w-[380px]"><ModelSelect label={`Model for ${model}`} value={target} onChange={setTarget} options={choices(all.providers, [])} /></div>
      {error && <p className="mt-1 text-bad">{error}</p>}
    </Note>
  );
}

export default function Home() {
  const { all, base, reload, go } = useHub();
  const [rows, setRows] = useState<Row[]>([]);
  const [appId, setAppId] = useState(all.apps[0]?.id ?? '');
  const [error, setError] = useState('');
  useEffect(() => {
    const look = () => { if (!document.hidden) void api.usageRecent(5).then(setRows, () => {}); };
    look();
    const timer = setInterval(look, 3000);
    const slow = setInterval(() => { if (!document.hidden) void reload(); }, 10_000);
    return () => { clearInterval(timer); clearInterval(slow); };
  }, [reload]);
  const app = all.apps.find((a) => a.id === appId) ?? all.apps[0];
  const models = all.providers.reduce((n, p) => n + p.models.length, 0);
  const moveOn = async () => {
    try {
      await api.setPort(await api.freePort());
      setError('');
    } catch (e) { setError(api.errorText(e)); }
    await reload();
  };
  const again = () => api.setPort(all.port).then(() => setError(''), (e) => setError(api.errorText(e))).then(reload);
  return (
    <Screen title="Home">
      {all.problems.map((p) => <Note key={p} tone="bad">{p}</Note>)}
      {all.providers.filter((p) => p.key_missing).map((p) => (
        <Note key={p.id} tone="warn" side={<Button onClick={() => go('providers')}>Open</Button>}>The key of {p.name} could not be taken over from the earlier version. Paste it again.</Note>
      ))}
      <Card>
        <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
          <div className="min-w-[220px] flex-1">
            <p className="text-[17px] font-semibold"><span aria-hidden className={all.running ? 'text-good' : 'text-bad'}>● </span>{all.running ? 'Running' : 'Not running'}</p>
            <p className="text-muted">{models} {models === 1 ? 'model' : 'models'} from {all.providers.length} {all.providers.length === 1 ? 'provider' : 'providers'}</p>
          </div>
          <div className="flex items-center gap-2">
            <code className="rounded-lg border border-line bg-bg px-3 py-1.5 font-mono">{base}/v1</code>
            <Copy text={`${base}/v1`} label="Copy address" />
            {app && <Copy text={() => api.appKey(app.id)} label="Copy key" />}
          </div>
        </div>
        {!all.running && (
          <div className="mt-3">
            <Note tone="bad" side={<><Button onClick={() => void again()}>Try again</Button><Button look="main" onClick={() => void moveOn()}>Use a free port</Button></>}>
              {error || all.gateway_problem || 'The gateway did not start.'} With another port, change the address in your programs too.
            </Note>
          </div>
        )}
      </Card>
      {all.unknown.map((u) => <Unknown key={u.model} {...u} />)}
      {all.troubles.slice(0, 3).map((t) => <Note key={t.model} tone="warn"><b>{t.model}</b>: {t.message}</Note>)}
      {all.providers.length === 0 && <Note side={<Button look="main" onClick={() => go('providers')}>Add a provider</Button>}>There are no models yet. Add your first provider.</Note>}
      {app && (
        <Card title="Connect a program" side={all.apps.length > 1 && (
          <Select aria-label="App" value={app.id} onChange={(e) => setAppId(e.target.value)}>{all.apps.map((a) => <option key={a.id} value={a.id}>{a.name}</option>)}</Select>
        )}><Connect appId={app.id} /></Card>
      )}
      <Card title="Last requests" side={<Button look="quiet" onClick={() => go('usage')}>All usage</Button>}>
        {rows.length ? <Requests rows={rows} /> : <p className="text-muted">Nothing yet. Requests show up here without what was said in them.</p>}
      </Card>
    </Screen>
  );
}
