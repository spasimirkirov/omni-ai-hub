import { useEffect, useState } from 'react';
import * as api from './api.ts';
import { useHub } from './state.tsx';
import { Button, Modal, Note } from './ui.tsx';

/** A program asks to use the models: over whatever screen is open. */
export default function Asking() {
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
      <p><b>{asking.name}</b> wants to use your models. What it uses is charged to your providers, and you see it in Usage.</p>
      <p className="mt-2 text-muted">Allow it only if you have just pressed Connect in {asking.name}. You can limit it or disconnect it in Connections.</p>
      {error && <div className="mt-3"><Note tone="bad">{error}</Note></div>}
      <div className="mt-4 flex justify-end gap-2">
        <Button data-first disabled={busy} onClick={() => void answer(false)}>Not now</Button>
        <Button look="main" busy={busy} onClick={() => void answer(true)}>Allow</Button>
      </div>
    </Modal>
  );
}
