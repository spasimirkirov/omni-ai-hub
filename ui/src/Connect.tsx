import { useState } from 'react';
import * as api from './api.ts';
import { modelFor } from './logic.ts';
import { snippets } from './snippets.ts';
import { useHub } from './state.tsx';
import { Copy, Note, Tabs } from './ui.tsx';

/** How to connect a program: the key is shown as dots and put in only when copied. */
export default function Connect({ appId }: { appId: string }) {
  const { all, base, presets } = useHub();
  const [tab, setTab] = useState('any');
  const app = all.apps.find((a) => a.id === appId);
  const find = (key: string, model: string) => {
    const all = snippets(base, key, model);
    return all.find((s) => s.id === tab) ?? all[0]!;
  };
  const names = snippets(base, '', '');
  const found = modelFor(names.find((s) => s.id === tab)?.agent, all.providers, all.aliases, presets, app?.models);
  const model = found ?? 'provider/model';
  const current = find('omni-••••••••', model);
  // As high as the longest one: the page below does not move from one program to another.
  const lines = Math.max(...names.map((s) => s.code.split('\n').length));
  const needsKey = current.code.includes('••••');
  const withKey = async () => find(await api.appKey(appId), model).code;
  return (
    <div>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Tabs label="Program" tabs={names.map((s) => [s.id, s.name])} value={current.id} onChange={setTab} />
        <span className="flex gap-2">
          {!needsKey && <Copy text={() => api.appKey(appId)} label="Copy key" />}
          <Copy text={needsKey ? withKey : current.code} label={needsKey ? 'Copy with key' : 'Copy'} />
        </span>
      </div>
      <pre className="mt-2 overflow-hidden rounded-lg border border-line bg-bg p-3 font-mono text-[13px] leading-5 break-words whitespace-pre-wrap" style={{ minHeight: lines * 20 + 26 }}>{current.code}</pre>
      {!found && all.providers.length > 0 && <div className="mt-2"><Note tone="warn">None of the models that are on can answer this program yet.</Note></div>}
      <p className="mt-1 min-h-10 text-[13px] text-muted">{current.hint}</p>
    </div>
  );
}
