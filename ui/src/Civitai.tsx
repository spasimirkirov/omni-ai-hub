import { useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import type { CivitaiView } from './types.ts';
import { Button, Card, Field, Input, Link, Note, Toast } from './ui.tsx';

/** Where the LoRAs are looked up, and the user's own key for it. */
export function CivitaiCard({ onSaved }: { onSaved?: () => void }) {
  const [view, setView] = useState<CivitaiView | null>(null);
  const [address, setAddress] = useState('');
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const [waiting, setWaiting] = useState(false);
  const open = useRef(false);
  open.current = waiting;
  useEffect(() => () => { if (open.current) void api.cancelSignIn(); }, []);
  const signIn = async () => {
    setWaiting(true);
    try {
      await api.civitaiSignIn();
      await look();
      setSaid({ tone: 'good', text: 'You are signed in to Civitai.' });
      onSaved?.();
    } catch (e) { const text = api.errorText(e); if (!text.includes('was cancelled')) setSaid({ tone: 'bad', text }); }
    setWaiting(false);
  };
  const look = () => api.civitaiView().then((v) => { setView(v); setAddress(v.address); });
  useEffect(() => { void look(); }, []);
  const save = async (remove = false) => {
    setBusy(true);
    try {
      setSaid({ tone: 'good', text: await api.civitaiSave(address, key, remove) });
      setKey('');
      await look();
      onSaved?.();
    } catch (e) { setSaid({ tone: 'bad', text: api.errorText(e) }); }
    setBusy(false);
  };
  return (
    <Card title="Civitai">
      {said && <Toast tone={said.tone} onClose={() => setSaid(null)}>{said.text}</Toast>}
      <p className="mb-4 max-w-[100ch] text-muted">The biggest place for LoRAs. Looking around needs no key, but about half of the makers let only signed in people download. The Hub may then only look at models and download them; tick <b>Stay connected</b> there, or it lasts an hour. You find the LoRAs under ComfyUI › Get LoRAs.</p>
      {view?.ended && <Note tone="warn">Your sign-in to Civitai has ended. Sign in again to download those that need an account{view.key_hint && '; until then your key is used'}.</Note>}
      <div className="my-4 flex items-center gap-2">
        {view && view.who !== null ? <><span className="font-semibold text-good">✓ Signed in{view.who && ` as ${view.who}`}</span><Button look="quiet" onClick={() => void api.civitaiSignOut().then(look)}>Sign out</Button></>
          : <><Button look="main" busy={waiting} onClick={() => void signIn()}>{waiting ? 'Waiting for your browser…' : view?.ended ? 'Sign in again' : 'Sign in with Civitai'}</Button>{waiting && <Button look="quiet" onClick={() => void api.cancelSignIn()}>Cancel</Button>}</>}
      </div>
      <details open={!!view?.key_hint || (!!view && view.address !== view.own_address)}>
      <summary className="mb-3 cursor-pointer text-muted">Or use a key, or another address</summary>
      <p className="mb-3 text-[13px] text-muted">A key is free: <Link url="https://civitai.com/user/account">open your account</Link>, find <b>API keys</b> under Security & Apps, press <b>Add API key</b> and paste it here.</p>
      <form onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <div className="grid grid-cols-2 gap-4">
          <Field label="API key (optional)" hint={view?.key_hint ? <>Saved: {view.key_hint} <Button look="quiet" className="!px-1 !py-0" disabled={busy} onClick={() => void save(true)}>Remove it</Button></> : 'It is kept in the safe place of your system for keys'}>
            {(id) => <Input id={id} type="password" value={key} placeholder={view?.key_hint ? 'Paste to replace' : ''} onChange={(e) => setKey(e.target.value)} />}
          </Field>
          <Field label="Address" hint={view && address !== view.own_address ? <Button look="quiet" className="!px-1 !py-0" onClick={() => setAddress(view.own_address)}>Back to the usual one</Button> : 'Leave it as it is, unless you know you need another'}>
            {(id) => <Input id={id} value={address} onChange={(e) => setAddress(e.target.value)} />}
          </Field>
        </div>
        <div className="mt-3 flex justify-end"><Button type="submit" busy={busy}>Test and save</Button></div>
      </form>
      </details>
    </Card>
  );
}
