import { useEffect, useState } from 'react';
import * as api from './api.ts';
import { gigabytes } from './live.ts';
import { useHub } from './state.tsx';
import type { Preset, Want } from './types.ts';
import { Button, Modal, Note } from './ui.tsx';

/** What programs ask for: over whatever screen is open. */
export default function Asking() {
  const { all } = useHub();
  const want = all.wants.find((w) => w.status === 'waiting');
  return <>{all.asking.length ? <Connecting /> : want ? <Wanting key={want.id} want={want} /> : <Wishing />}<Working /></>;
}

/** Where the rest is done by hand: a key, a sign-in, a folder. */
const place = (w: Want, presets: Preset[]): Parameters<ReturnType<typeof useHub>['go']> => w.kind === 'tool' ? ['tools'] : w.kind === 'model' ? ['providers', 'images', 'comfyui'] : ['providers', presets.find((p) => p.id === w.what)?.services[0], w.what];

/** A program asks for something that is not here or not on. */
function Wanting({ want }: { want: Want }) {
  const { reload, go, presets } = useHub();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  useEffect(() => { const timer = setInterval(() => void reload(), 2000); return () => clearInterval(timer); }, [reload]);
  const byHand = want.kind === 'provider' && !presets.find((p) => p.id === want.what)?.key_optional;
  // The Hub never installs ComfyUI: it uses the user's own.
  const own = want.kind === 'provider' && want.what === 'comfyui';
  const model = want.kind === 'model';
  const answer = async (allow: boolean, always = false) => {
    setBusy(true);
    try {
      await api.answerWant(want.id, allow, always);
      if (allow && byHand) go(...place(want, presets));
    } catch (e) { setError(api.errorText(e)); }
    await reload();
    setBusy(false);
  };
  return (
    <Modal title={`${want.app_name} asks for ${want.name}`} onClose={() => void answer(false)}>
      {want.about && <p>{want.about}</p>}
      {model ? <p className="mt-2">{want.installed ? 'It is on this computer already and is turned on.' : `It is downloaded${want.size > 0 ? `, about ${gigabytes(want.size)}` : ''}.`} All your programs can use it then.</p>
        : <p className="mt-2">{want.kind === 'tool' ? `${want.installed ? 'It is turned on' : 'It is installed'}, and ${want.app_name} may use it. You are still asked before each use.`
        : own ? 'The copy on this computer is added, and nothing is downloaded. If the Hub has to ask which copy, you see it here. All your programs can use it then.'
        : byHand ? 'It needs a key. The page where you add it opens.' : 'It is added, and what it needs is downloaded. All your programs can use it then.'}</p>}
      {want.warning && <p className="mt-2 text-warn">! {want.warning}</p>}
      <p className="mt-2 text-[13px] text-muted">Allow it only if you have just asked for it in {want.app_name}.</p>
      {error && <div className="mt-3"><Note tone="bad">{error}</Note></div>}
      <div className="mt-4 flex justify-end gap-2">
        <Button data-first disabled={busy} onClick={() => void answer(false)}>Not now</Button>
        {model && <Button disabled={busy} title={`${want.app_name} may download models by itself. You can change it in Connections.`} onClick={() => void answer(true, true)}>Always allow {want.app_name}</Button>}
        <Button look="main" busy={busy} onClick={() => void answer(true)}>{model && !want.installed ? 'Download' : byHand ? 'Add a key' : want.installed || own ? 'Allow' : 'Install'}</Button>
      </div>
    </Modal>
  );
}

/** What is being installed for a program, in the corner. */
function Working() {
  const { all, reload, go, presets } = useHub();
  const list = all.wants.filter((w) => ['working', 'needs_user', 'failed'].includes(w.status));
  const open = list.some((w) => w.status !== 'failed');
  useEffect(() => {
    if (!open) return;
    const timer = setInterval(() => void reload(), 2000);
    return () => clearInterval(timer);
  }, [open, reload]);
  if (!list.length) return null;
  const close = (w: Want) => void api.forgetWant(w.id).then(reload);
  return (
    <div role="status" className="fixed right-5 bottom-5 z-40 flex w-96 flex-col gap-2">
      {list.map((w) => (
        <div key={w.id} className="flex items-center gap-3 rounded-2xl border border-line bg-panel p-4 shadow-lg">
          {w.status === 'working' && <span className="size-5 shrink-0 animate-spin rounded-full border-2 border-accent border-t-transparent" aria-hidden />}
          <span className="min-w-0 flex-1"><b>{w.name}</b><span className="block text-[13px] break-words text-muted">{w.status === 'working' ? `Getting it ready for ${w.app_name}…` : w.status === 'needs_user' ? 'One more step is yours' : w.problem}</span></span>
          {w.status === 'needs_user' && <Button look="main" onClick={() => go(...place(w, presets))}>Open</Button>}
          {w.status !== 'working' && <Button look="quiet" className="!px-1.5" aria-label={`Close the note about ${w.name}`} onClick={() => close(w)}>✕</Button>}
        </div>
      ))}
    </div>
  );
}

/** A program wants to use a shared tool. */
function Wishing() {
  const { all, reload } = useHub();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const wish = all.wishes[0];
  useEffect(() => {
    if (!wish) return;
    setError('');
    const timer = setInterval(() => void reload(), 2000);
    return () => clearInterval(timer);
  }, [wish?.id, reload]);
  if (!wish) return null;
  const answer = async (word: 'once' | 'always' | 'no') => {
    setBusy(true);
    try { await api.answerWish(wish.id, word); } catch (e) { setError(api.errorText(e)); }
    await reload().catch(() => {});
    setBusy(false);
  };
  return (
    <Modal key={wish.id} title={`${wish.app} wants to use ${wish.server}`} onClose={() => void answer('no')}>
      <p>What it wants to do: <b>{wish.tool.replaceAll('_', ' ')}</b></p>
      {wish.changed && <p className="mt-2 text-warn">! This tool has changed since you allowed it.</p>}
      <pre className="mt-3 max-h-60 overflow-auto rounded-lg bg-raised p-3 text-[13px] break-words whitespace-pre-wrap select-text">{wish.input}</pre>
      <p className="mt-3 text-[13px] text-muted">You choose what {wish.app} may use in Connections.</p>
      {error && <div className="mt-3"><Note tone="bad">{error}</Note></div>}
      <div className="mt-4 flex justify-end gap-2">
        <Button data-first disabled={busy} onClick={() => void answer('no')}>No</Button>
        <Button disabled={busy} onClick={() => void answer('always')}>Always allow this one</Button>
        <Button look="main" busy={busy} onClick={() => void answer('once')}>Allow once</Button>
      </div>
    </Modal>
  );
}

/** A program asks to use the models. */
function Connecting() {
  const { all, reload } = useHub();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const asking = all.asking[0];
  // The program may give up while the question is open.
  useEffect(() => {
    if (!asking) return;
    setError('');
    const timer = setInterval(() => void reload(), 2000);
    return () => clearInterval(timer);
  }, [asking?.id, reload]);
  if (!asking) return null;
  const answer = async (allow: boolean) => {
    setBusy(true);
    try {
      await api.answerProgram(asking.id, allow);
      await reload();
    } catch (e) { setError(api.errorText(e)); }
    setBusy(false);
  };
  return (
    <Modal key={asking.id} title={`Connect ${asking.name}?`} onClose={() => void answer(false)}>
      <p><b>{asking.name}</b> wants to use your models. What it uses is charged to your providers, and you see it in Usage &amp; Costs.</p>
      <p className="mt-2 text-muted">Allow it only if you have just pressed Connect in {asking.name}. You can limit it or disconnect it in Connections.</p>
      {error && <div className="mt-3"><Note tone="bad">{error}</Note></div>}
      <div className="mt-4 flex justify-end gap-2">
        <Button data-first disabled={busy} onClick={() => void answer(false)}>Not now</Button>
        <Button look="main" busy={busy} onClick={() => void answer(true)}>Allow</Button>
      </div>
    </Modal>
  );
}
