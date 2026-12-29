import { useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import type { Provider } from './types.ts';
import { Button, Note } from './ui.tsx';

/** Signs in to OpenRouter in the browser: its key comes by itself, nothing is copied. */
export default function SignIn({ onAdded }: { onAdded: (provider: Provider) => void }) {
  const [waiting, setWaiting] = useState(false);
  const [error, setError] = useState('');
  // Which try the answer belongs to: a cancelled one says nothing more.
  const attempt = useRef(0);
  const stop = () => {
    attempt.current++;
    setWaiting(false);
    void api.cancelSignIn();
  };
  const open = useRef(false);
  open.current = waiting;
  useEffect(() => () => { if (open.current) void api.cancelSignIn(); }, []);
  const start = async () => {
    const mine = ++attempt.current;
    setWaiting(true);
    setError('');
    try {
      const provider = await api.openrouterSignIn();
      if (attempt.current === mine) onAdded(provider);
    } catch (e) {
      if (attempt.current === mine) { setError(api.errorText(e)); setWaiting(false); }
    }
  };
  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center gap-2">
        <Button look="main" busy={waiting} onClick={() => void start()}>{waiting ? 'Waiting for your browser…' : 'Connect with OpenRouter'}</Button>
        {waiting && <Button look="quiet" onClick={stop}>Cancel</Button>}
      </div>
      {error && <Note tone="bad">{error}</Note>}
    </div>
  );
}
