import { Check, Download, Square } from 'lucide-react';
import { useState } from 'react';
import * as api from './api.ts';
import { partOf } from './downloads.ts';
import { gigabytes } from './live.ts';
import { SERVICE_LABELS } from './logic.ts';
import RatedModels from './RatedModels.tsx';
import type { FoundModel } from './types.ts';
import { usePaging } from './usePaging.tsx';
import { useDownload, useWork, work } from './working.ts';
import { Button, cx, Input, Link, Select, Tabs as Switch, Toast, Toggle } from './ui.tsx';

type Kind = 'chat' | 'vision' | 'embeddings';
type Asked = { kind: Kind; words: string; newest: boolean; fits: boolean };
const NAME = 'model-search';
function lastAsked(): Partial<Asked> { try { return (JSON.parse(localStorage.getItem(NAME) ?? '{}') ?? {}) as Partial<Asked>; } catch { return {}; } }
export const FIT = { fits: ['text-good', 'Fits your computer'], slower: ['text-warn', '! Works, but slower'], too_big: ['text-bad', '! Too big for this computer'] } as const;
const many = (n: number) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1000 ? `${Math.round(n / 1000)}k` : `${n}`);
export const plain = (id: string) => id.toLowerCase().split('/').at(-1)!.split(/[:@]/)[0]!.replace(/-gguf$/, '');

/** Models of Hugging Face for Ollama or LM Studio, which download them themselves. `here`: what it has, by its own names. */
export default function GetModels(props: { engine: string; name: string; here: string[]; onDone: () => Promise<unknown> }) {
  const [place, setPlace] = useState<'all' | 'rated'>(localStorage.getItem('model-place') === 'rated' ? 'rated' : 'all');
  return (
    <div className="flex flex-col gap-4">
      <div className="self-start"><Switch label="Where from" value={place} onChange={(p) => { setPlace(p); localStorage.setItem('model-place', p); }} tabs={[['all', 'Hugging Face'], ['rated', 'With scores']]} /></div>
      {place === 'rated' ? <RatedModels {...props} /> : <OnHuggingFace {...props} />}
    </div>
  );
}

function OnHuggingFace({ engine, name, here, onDone }: { engine: string; name: string; here: string[]; onDone: () => Promise<unknown> }) {
  const [last] = useState(lastAsked);
  const [kind, setKind] = useState<Kind>(last.kind === 'vision' || last.kind === 'embeddings' ? last.kind : 'chat');
  const [typed, setTyped] = useState(last.words ?? '');
  const [words, setWords] = useState(last.words ?? '');
  const [newest, setNewest] = useState(last.newest === true);
  const [fits, setFits] = useState(last.fits !== false);
  const [error, setError] = useState('');
  const keep = (change: Partial<Asked>) => localStorage.setItem(NAME, JSON.stringify({ kind, words, newest, fits, ...change } satisfies Asked));
  const find = (next: string) => { setWords(next); keep({ words: next }); };
  const { cards, busy, current, failed, again, pager, top } = usePaging<FoundModel>(JSON.stringify(['models', kind, words, newest, fits]), (next) => api.modelsFind({ service: kind, words, newest, fits, next }), setError);
  return (
    <div ref={top} className="flex scroll-mt-4 flex-col gap-4">
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
      <form className="flex flex-wrap gap-2" onSubmit={(e) => { e.preventDefault(); find(typed.trim()); }}>
        <Switch label="What for" value={kind} onChange={(k) => { setKind(k); keep({ kind: k }); }} tabs={[['chat', 'Chat'], ['vision', 'Sees pictures'], ['embeddings', 'Embeddings']]} />
        <Input aria-label="Search models on Hugging Face" placeholder="Search Hugging Face: qwen, gemma, coder…" className="!w-auto min-w-44 flex-1" value={typed} onChange={(e) => { setTyped(e.target.value); if (!e.target.value) find(''); }} />
        <Select aria-label="Order" className="!w-44" value={newest ? 'new' : 'most'} onChange={(e) => { setNewest(e.target.value === 'new'); keep({ newest: e.target.value === 'new' }); }}><option value="most">Most downloaded</option><option value="new">Newest</option></Select>
      </form>
      <div className="flex items-center gap-4"><p className="flex-1 text-[13px] text-muted">{name} downloads them itself. Anybody can put a model on Hugging Face and the Hub has not checked these, so take one from a maker you know.</p>
        <span className="flex shrink-0 items-center gap-2" title="Whole on your graphics card, so it is quick. Turn it off to see also the slower and the too big ones."><Toggle label="Only what fits" on={fits} onChange={(on) => { setFits(on); keep({ fits: on }); }} />Only what fits</span></div>
      <ul className={cx('grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-4', busy && 'opacity-40')}>
        {cards.map((m) => <Card key={m.id} model={m} engine={engine} here={here} onDone={onDone} />)}
      </ul>
      {busy && <p role="status" className="py-6 text-center text-muted">Looking in Hugging Face…</p>}
      {!busy && current && !cards.length && <p className="py-6 text-center text-muted">{pager ? 'Nothing on this page. Look at the next one.' : 'Nothing found. Try other words.'}</p>}
      {failed && <Button className="self-center" onClick={again}>Look again from the first page</Button>}
      {pager}
    </div>
  );
}

function Card({ model, engine, here, onDone }: { model: FoundModel; engine: string; here: string[]; onDone: () => Promise<unknown> }) {
  const [tag, setTag] = useState(model.best);
  const size = model.sizes.find((s) => s.tag === tag) ?? model.sizes[0]!;
  const id = `${engine}/${model.id}:${size.tag}`;
  const now = useWork(`get/${id}`);
  const job = useDownload(id);
  const going = job?.state === 'now' ? job : undefined;
  const part = going ? partOf(going) : null;
  // LM Studio has names of its own, without the size.
  const has = engine.startsWith('ollama') ? here.some((h) => h.toLowerCase() === `${model.id}:${size.tag}`.toLowerCase()) : here.some((h) => plain(h) === plain(model.id));
  const [tone, fit] = size.fit ? FIT[size.fit] : ['text-muted', 'Its size is not known yet'];
  const small = 'shrink-0 !w-[104px] !px-2 !py-1 text-[13px]';
  return (
    <li className="flex flex-col rounded-2xl border border-line bg-panel transition-colors hover:border-muted">
      <div className="flex flex-1 flex-col gap-1.5 p-4">
        <b className="truncate text-[15px]" title={model.id}>{model.name}</b>
        <p className="truncate text-[13px] text-muted" title={model.by}>{model.by} · {many(model.downloads)} downloads</p>
        <p className="flex flex-wrap gap-1">{model.services.map((s) => <span key={s} className="rounded bg-raised px-1.5 py-0.5 text-[12px] text-muted">{SERVICE_LABELS[s]}</span>)}
          {model.parameters > 0 && <span className="rounded bg-raised px-1.5 py-0.5 text-[12px] text-muted" title="How big it is: more knows more, and needs more memory">{(model.parameters / 1e9).toFixed(model.parameters < 1e10 ? 1 : 0)}B</span>}
          {model.context > 0 && <span className="rounded bg-raised px-1.5 py-0.5 text-[12px] text-muted" title="How much it can read at once, in tokens">reads {many(model.context)}</span>}</p>
        <p className={cx('mt-1 text-[13px]', tone)}>{fit}</p>
        <p className="flex justify-between gap-2 text-[12px]"><span className="truncate text-muted" title={model.license}>{model.license}</span><span className="shrink-0"><Link url={model.page}>Its page</Link></span></p>
        {now.error && <p role="alert" className="text-[12px] break-words text-bad">{now.error}</p>}
      </div>
      <div className="relative flex h-12 items-center gap-2 border-t border-line px-3">
        {going && <span className="absolute -top-px left-0 h-0.5 bg-accent" style={{ width: `${part ?? 0}%` }} aria-hidden />}
        <Select aria-label={`Size of ${model.name}`} title="The same model, packed more or less. Q4 is the usual choice; bigger is a little better." className="min-w-0 flex-1 !py-1 text-[13px]" disabled={!!going || now.busy} value={size.tag} onChange={(e) => setTag(e.target.value)}>
          {model.sizes.map((s) => <option key={s.tag} value={s.tag}>{s.tag}{s.size > 0 && `, about ${gigabytes(s.size)}`}{s.fit === 'too_big' && ' (too big)'}</option>)}
        </Select>
        {has ? <span className="inline-flex w-[104px] shrink-0 items-center justify-center gap-1 text-[13px] text-good"><Check size={14} aria-hidden />Installed</span>
          : going ? <Button className={small} disabled={!going.can_stop} title={going.can_stop ? 'Stop the download' : 'Stop it in LM Studio'} onClick={() => void api.downloadStop(going.id)}><Square size={11} fill="currentColor" aria-hidden />{part === null ? 'Waiting' : `${Math.round(part)}%`}</Button>
          : <Button className={small} busy={now.busy} disabled={size.fit === 'too_big'} aria-label={`Download ${model.name}`} onClick={() => void work(`get/${id}`, () => api.modelGet(id).then(onDone))}>{!now.busy && <Download size={14} aria-hidden />}Download</Button>}
      </div>
    </li>
  );
}
