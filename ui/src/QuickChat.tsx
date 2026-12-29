import { useState } from 'react';
import * as api from './api.ts';
import { chatReader } from './chat.ts';
import { seconds, trialModel } from './logic.ts';
import type { Provider } from './types.ts';
import { Button, Input, Note } from './ui.tsx';

/** One question to a new connection, to see it work. */
export default function QuickChat({ provider }: { provider: Provider }) {
  const model = trialModel(provider);
  const [question, setQuestion] = useState('Say hello in three languages.');
  const [answer, setAnswer] = useState('');
  const [state, setState] = useState<{ busy: boolean; error: string; ms: number | null }>({ busy: false, error: '', ms: null });
  if (!model) return <p className="text-muted">Try its models in the Playground.</p>;
  const send = async () => {
    setAnswer('');
    setState({ busy: true, error: '', ms: null });
    let status = 0;
    let raw = '';
    const read = chatReader((c) => setAnswer((a) => a + c.text));
    const json = { model: `${provider.id}/${model.id}`, stream: true, messages: [{ role: 'user', content: question }] };
    let ms: number | null = null;
    const error = await api.play({ path: '/chat/completions', json }, (e) => {
      if (e.event === 'start') status = e.status;
      else if (e.event === 'text') { if (status < 300) read(e.text); else raw += e.text; }
      else if (e.event === 'end') ms = e.row?.total_ms ?? null;
    }).done.then(() => (status < 300 ? '' : api.problemIn(raw) || `HTTP ${status}`), api.errorText);
    setState({ busy: false, error, ms });
  };
  return (
    <form className="flex flex-col gap-2" onSubmit={(e) => { e.preventDefault(); void send(); }}>
      <div className="flex gap-2">
        <Input aria-label="Question" value={question} onChange={(e) => setQuestion(e.target.value)} />
        <Button look="main" type="submit" busy={state.busy} disabled={!question.trim()}>Ask</Button>
      </div>
      {answer && <p aria-live="polite" className="rounded-lg bg-raised p-3 whitespace-pre-wrap">{answer}</p>}
      {state.error && <Note tone="bad">{state.error}</Note>}
      <p className="text-[13px] text-muted">{model.id}{state.ms !== null && ` · ${seconds(state.ms)}`}</p>
    </form>
  );
}
