import { useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import type { HuggingFaceView } from './types.ts';
import { Button, Card, Field, Input, Link, Note, Toast } from './ui.tsx';

/** For the models whose makers give them only to people who signed in and agreed to something. */
export function HuggingFaceCard({ onSaved }: { onSaved?: () => void }) {
  const [view, setView] = useState<HuggingFaceView | null>(null);
  const [key, setKey] = useState('');
  const [busy, setBusy] = useState(false);
  const [waiting, setWaiting] = useState(false);
  const [said, setSaid] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const open = useRef(false);
  open.current = waiting;
  useEffect(() => () => { if (open.current) void api.cancelSignIn(); }, []);
  const look = () => api.hfView().then(setView);
  useEffect(() => { void look(); }, []);
  const signIn = async () => {
    setWaiting(true);
    try {
      await api.hfSignIn();
      await look();
      setSaid({ tone: 'good', text: 'You are signed in to Hugging Face.' });
      onSaved?.();
    } catch (e) { const text = api.errorText(e); if (!text.includes('was cancelled')) setSaid({ tone: 'bad', text }); }
    setWaiting(false);
  };
  const save = async (value: string) => {
    setBusy(true);
    try {
      setSaid({ tone: 'good', text: await api.hfSave(value) });
      setKey('');
      await look();
      if (value) onSaved?.();
    } catch (e) { setSaid({ tone: 'bad', text: api.errorText(e) }); }
    setBusy(false);
  };
  return (
    <Card title="Hugging Face">
      {said && <Toast tone={said.tone} onClose={() => setSaid(null)}>{said.text}</Toast>}
      <p className="max-w-[100ch] text-muted">Most models there need no account. Some makers want you to sign in and agree to their terms first: you do that on the page of the model. The Hub may then only read such public models, nothing private.</p>
      {view?.ended && <div className="mt-4"><Note tone="warn">Your sign-in to Hugging Face has ended{view.key_hint && '; until you sign in again your key is used'}.</Note></div>}
      <div className="my-4 flex items-center gap-2">
        {view && view.who !== null ? <><span className="font-semibold text-good">✓ Signed in{view.who && ` as ${view.who}`}</span><Button look="quiet" onClick={() => void api.hfSignOut().then(look)}>Sign out</Button></>
          : <><Button look="main" busy={waiting} onClick={() => void signIn()}>{waiting ? 'Waiting for your browser…' : view?.ended ? 'Sign in again' : 'Sign in with Hugging Face'}</Button>{waiting && <Button look="quiet" onClick={() => void api.cancelSignIn()}>Cancel</Button>}</>}
      </div>
      <details open={!!view?.key_hint}>
        <summary className="mb-3 cursor-pointer text-muted">Or use a key</summary>
        <form className="flex max-w-[640px] items-start gap-3" onSubmit={(e) => { e.preventDefault(); if (key.trim()) void save(key); }}>
          <div className="flex-1"><Field label="Access token" hint={view?.key_hint ? <>Saved: {view.key_hint} <Button look="quiet" className="!px-1 !py-0" disabled={busy} onClick={() => void save('')}>Remove it</Button></> : <>Free, <Link url="https://huggingface.co/settings/tokens">made here</Link>: one that may only read is enough.</>}>
            {(id) => <Input id={id} type="password" value={key} placeholder={view?.key_hint ? 'Paste to replace' : 'hf_…'} onChange={(e) => setKey(e.target.value)} />}
          </Field></div>
          <Button type="submit" className="mt-7" busy={busy} disabled={!key.trim()}>Test and save</Button>
        </form>
      </details>
    </Card>
  );
}
