import { useEffect, useState } from 'react';
import * as api from '../api.ts';
import Connect from '../Connect.tsx';
import { presetForKey } from '../logic.ts';
import QuickChat from '../QuickChat.tsx';
import SignIn from '../SignIn.tsx';
import { BASALT_KEY } from '../Basalt.tsx';
import { useHub } from '../state.tsx';
import type { Found, Provider } from '../types.ts';
import { Button, Card, Copy, cx, Field, Input, Link, Note, Toggle } from '../ui.tsx';

type Way = 'easy' | 'cheap' | 'local' | 'all';
const WAYS: { id: Way; title: string; text: string }[] = [
  { id: 'easy', title: 'Easiest', text: 'Sign in once in your browser. Many models, free ones too.' },
  { id: 'cheap', title: 'Cheapest', text: 'Providers that let you begin without paying.' },
  { id: 'local', title: 'On my computer', text: 'Free and private. Bigger models need a strong PC.' },
  { id: 'all', title: 'All providers', text: 'You have a key already, or know which one you want.' },
];

export default function Welcome() {
  const { all, presets, reload, go } = useHub();
  const [key, setKey] = useState('');
  const [chosen, setChosen] = useState('');
  const [way, setWay] = useState<Way>('easy');
  const [found, setFound] = useState<Found[] | null>(null);
  const [busy, setBusy] = useState('');
  const [error, setError] = useState('');
  const [added, setAdded] = useState<Provider | null>(null);
  const look = () => {
    setFound(null);
    api.detectLocal().then(setFound, () => setFound([]));
  };
  useEffect(look, []);

  const online = presets.filter((p) => p.category === 'cloud');
  const cloud = way === 'cheap' ? online.filter((p) => p.free_start) : online;
  const preset = cloud.find((p) => p.id === chosen) ?? presetForKey(key, cloud);
  /** null: the key its own app has here. */
  const add = async (id: string, withKey: string | null) => {
    setBusy(id);
    setError('');
    try {
      setAdded(await (withKey === null ? api.basaltAdd() : api.quickAdd(id, withKey)));
      setKey('');
      await reload();
    } catch (e) {
      setError(api.errorText(e));
    }
    setBusy('');
  };
  const signedIn = (provider: Provider) => { setAdded(provider); void reload(); };
  const choose = (next: Way) => { setWay(next); setChosen(''); setError(''); };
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
          Already here: {all.providers.map((p) => p.name).join(', ')}.
        </Note>
      )}
      <div role="group" aria-label="How to begin" className="grid grid-cols-2 gap-2">
        {WAYS.map((w) => (
          <button key={w.id} type="button" aria-pressed={way === w.id} disabled={!!busy} onClick={() => choose(w.id)}
            className={cx('rounded-xl border p-4 text-left transition', way === w.id ? 'border-accent bg-accent-soft' : 'border-line bg-panel hover:border-accent')}>
            <b className="block text-[15px]">{w.title}</b>
            <span className="text-[13px] text-muted">{w.id === 'local' && found?.length ? `${found.map((f) => f.name).join(' and ')} ${found.length === 1 ? 'is' : 'are'} running now.` : w.text}</span>
          </button>
        ))}
      </div>
      {way === 'easy' && (
        <Card title="One sign-in for many models">
          <p className="mb-3 text-muted">
            OpenRouter opens in your browser. Sign in or make a free account, allow Omni AI Hub, and come back here.
            Free models have a daily limit. For the others you add credit there, whenever you want.
          </p>
          <SignIn onAdded={signedIn} />
        </Card>
      )}
      {way === 'local' && (
        <Card title="Models on this computer" side={<Button onClick={look} busy={!found}>Look again</Button>}>
          <div className="flex flex-col gap-3">
            {found?.map((f) => (
              f.models === null ? (
                <form key={f.preset} className="flex items-end gap-2" onSubmit={(e) => { e.preventDefault(); if (key.trim() && !busy) void add(f.preset, key); }}>
                  <Button className="mb-[26px]" busy={busy === f.preset} disabled={!!busy} onClick={() => void add(f.preset, null)}>Use its key</Button>
                  <div className="flex-1"><Field label={`${f.name} is running on this computer. Paste its key`} hint={BASALT_KEY}>{(id) => <Input id={id} type="password" value={key} onChange={(e) => setKey(e.target.value)} />}</Field></div>
                  <Button look="main" type="submit" className="mb-[26px]" busy={busy === f.preset} disabled={!!busy || !key.trim()}>Use it</Button>
                </form>
              ) : <Note key={f.preset} tone="good" side={<Button look="main" busy={busy === f.preset} disabled={!!busy} onClick={() => void add(f.preset, '')}>Use it</Button>}>
                {f.name} is running on this computer with {f.models} {f.models === 1 ? 'model' : 'models'}. No key needed.
              </Note>
            ))}
            {found && !found.length && (
              <>
                <p className="text-muted">Install one of these, download a model in it, start it and look again.</p>
                <div className="flex gap-4"><Link url="https://ollama.com/download">Get Ollama</Link><Link url="https://lmstudio.ai/download">Get LM Studio</Link></div>
                <p className="text-[13px] text-muted">In LM Studio also turn on its server: Developer › Start Server.</p>
              </>
            )}
            {error && <Note tone="bad">{error}</Note>}
          </div>
        </Card>
      )}
      {(way === 'cheap' || way === 'all') && (
        <Card>
          <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); if (preset && key.trim() && !busy) void add(preset.id, key); }}>
            {way === 'cheap' ? (
              <div role="group" aria-label="Provider" className="flex flex-col gap-2">
                {cloud.map((p) => (
                  <div key={p.id} className={cx('flex items-center justify-between gap-3 rounded-lg border p-3', preset?.id === p.id ? 'border-accent' : 'border-line')}>
                    <button type="button" aria-pressed={preset?.id === p.id} onClick={() => setChosen(p.id)} className="min-w-0 flex-1 text-left">
                      <b>{p.name}</b><span className="block text-[13px] text-muted">{p.free_start}</span>
                    </button>
                    <span className="shrink-0"><Link url={p.key_url}>Get a key</Link></span>
                  </div>
                ))}
                <p className="text-[13px] text-muted">Limits and rules are the provider's own and change. Check them on its page.</p>
              </div>
            ) : (
              <div role="group" aria-label="Provider" className="flex flex-wrap gap-1.5">
                {cloud.map((p) => (
                  <Button key={p.id} look={preset?.id === p.id ? 'main' : 'plain'} aria-pressed={preset?.id === p.id} onClick={() => setChosen(p.id)}>{p.name}</Button>
                ))}
              </div>
            )}
            <Field label="Paste an API key" hint={preset ? <>This goes to <b className="text-ink">{preset.name}</b> only. {preset.key_url && <Link url={preset.key_url}>Get a key</Link>}</> : key.trim() ? 'Which provider is it from? Choose above.' : 'It is kept in the key store of your computer.'}>
              {(id) => <Input id={id} type="password" value={key} placeholder="sk-…" onChange={(e) => setKey(e.target.value)} />}
            </Field>
            {error && <Note tone="bad">{error}</Note>}
            <Button look="main" type="submit" busy={!!busy} disabled={!preset || !key.trim()}>Add {preset?.name ?? 'provider'}</Button>
          </form>
        </Card>
      )}
      <div className="flex justify-between">
        <Button look="quiet" onClick={() => void finish('providers')}>Another server or address</Button>
        <Button look="quiet" onClick={() => void finish()}>Skip</Button>
      </div>
    </div>
  );
}
