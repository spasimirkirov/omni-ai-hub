import { useEffect, useState } from 'react';
import * as api from '../api.ts';
import Connect from '../Connect.tsx';
import { presetForKey } from '../logic.ts';
import QuickChat from '../QuickChat.tsx';
import { useHub } from '../state.tsx';
import type { Found, Provider } from '../types.ts';
import { Button, Card, Copy, Field, Input, Link, Note, Toggle } from '../ui.tsx';

export default function Welcome() {
  const { all, presets, reload, go } = useHub();
  const [key, setKey] = useState('');
  const [chosen, setChosen] = useState('');
  const [found, setFound] = useState<Found[]>([]);
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const [added, setAdded] = useState<Provider | null>(null);
  useEffect(() => { api.detectLocal().then(setFound, () => {}); }, []);

  const cloud = presets.filter((p) => p.category === 'cloud');
  const preset = cloud.find((p) => p.id === chosen) ?? presetForKey(key, cloud);
  const add = async (id: string, withKey: string) => {
    setBusy(id);
    setError('');
    try {
      setAdded(await api.quickAdd(id, withKey));
      setKey('');
      await reload();
    } catch (e) {
      setError(api.errorText(e));
    }
    setBusy('');
  };
  const finish = async (to?: 'providers') => {
    await api.saveSettings({ welcomed: true }).catch((e) => setError(api.errorText(e)));
    if (to) go(to);
    await reload();
  };
  const first = all.apps[0];

  if (added) {
    return (
      <div className="mx-auto flex max-w-[760px] flex-col gap-4 p-8">
        <h1 className="text-[26px] font-semibold"><span className="text-good" aria-hidden>✓ </span>{added.name} works</h1>
        <p className="text-muted">{added.models.length} {added.models.length === 1 ? 'model is' : 'models are'} on. Choose more in Providers any time.</p>
        {all.gateway_problem && <Note tone="bad">{all.gateway_problem} You can change the port in Settings.</Note>}
        <Card title="Try it"><QuickChat provider={added} /></Card>
        {first && (
          <Card title="Connect your programs">
            <p className="mb-3 text-muted">Every program uses the same address and key.</p>
            <Connect appId={first.id} />
          </Card>
        )}
        <Card>
          <div className="flex items-center justify-between gap-4">
            <span>Start with the computer, so your programs always find it</span>
            <Toggle label="Start with the computer" on={all.autostart} onChange={(on) => void api.setAutostart(on).then(reload, (e) => setError(api.errorText(e)))} />
          </div>
        </Card>
        {error && <Note tone="bad">{error}</Note>}
        <div className="flex justify-end gap-2">
          {first && <Copy text={() => api.appKey(first.id)} label="Copy key" />}
          <Button look="main" onClick={() => void finish()}>Done</Button>
        </div>
      </div>
    );
  }
  return (
    <div className="mx-auto flex max-w-[640px] flex-col gap-4 p-8">
      <div>
        <h1 className="text-[26px] font-semibold">Welcome to Omni AI Hub</h1>
        <p className="text-muted">Add one AI provider. All your programs then find its models at one address.</p>
      </div>
      {all.problems.map((p) => <Note key={p} tone="bad">{p}</Note>)}
      {all.providers.length > 0 && (
        <Note tone="good" side={<Button look="main" onClick={() => void finish()}>Continue</Button>}>
          Your {all.providers.length} providers from the earlier version are here: {all.providers.map((p) => p.name).join(', ')}.
        </Note>
      )}
      {found.map((f) => (
        <Note key={f.preset} tone="good" side={<Button look="main" busy={busy === f.preset} disabled={!!busy} onClick={() => void add(f.preset, '')}>Use it</Button>}>
          {f.name} is running on this computer with {f.models} {f.models === 1 ? 'model' : 'models'}. No key needed.
        </Note>
      ))}
      <Card>
        <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); if (preset && key.trim() && !busy) void add(preset.id, key); }}>
          <Field label="Paste an API key" hint={preset ? <>This goes to <b className="text-ink">{preset.name}</b> only. {preset.key_url && <Link url={preset.key_url}>Get a key</Link>}</> : key.trim() ? 'Which provider is it from? Choose below.' : 'It is kept in the key store of your computer.'}>
            {(id) => <Input id={id} type="password" autoFocus value={key} placeholder="sk-…" onChange={(e) => setKey(e.target.value)} />}
          </Field>
          <div role="group" aria-label="Provider" className="flex flex-wrap gap-1.5">
            {cloud.map((p) => (
              <Button key={p.id} look={preset?.id === p.id ? 'main' : 'plain'} aria-pressed={preset?.id === p.id} onClick={() => setChosen(p.id)}>{p.name}</Button>
            ))}
          </div>
          {error && <Note tone="bad">{error}</Note>}
          <Button look="main" type="submit" busy={!!busy} disabled={!preset || !key.trim()}>Add {preset?.name ?? 'provider'}</Button>
        </form>
      </Card>
      <div className="flex justify-between">
        <Button look="quiet" onClick={() => void finish('providers')}>Another server or address</Button>
        <Button look="quiet" onClick={() => void finish()}>Skip</Button>
      </div>
    </div>
  );
}
