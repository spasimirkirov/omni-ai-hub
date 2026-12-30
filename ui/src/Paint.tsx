import { useCallback, useEffect, useState } from 'react';
import * as api from './api.ts';
import { gigabytes } from './live.ts';
import { FITS } from './logic.ts';
import { download, Progress } from './Progress.tsx';
import type { PaintView } from './types.ts';
import { Button, Card, Confirm, cx, Link, Note } from './ui.tsx';

const BUILDS: Record<string, string> = { cuda12: 'NVIDIA (CUDA)', vulkan: 'Any graphics card (Vulkan)', cpu: 'No graphics card (very slow)', metal: 'Apple silicon (Metal)' };

/** Pictures the Hub makes by itself, with Stable Diffusion. `onChange` hears of models that came or went. */
export default function Paint({ onChange }: { onChange: () => void }) {
  const [view, setView] = useState<PaintView | null>(null);
  const [error, setError] = useState('');
  const [deleting, setDeleting] = useState<PaintView['sets'][number] | null>(null);
  const look = useCallback(() => api.paintView().then(setView, (e) => setError(api.errorText(e))), []);
  const downloading = !!view?.jobs.some((j) => !j.problem);
  useEffect(() => {
    let current = true;
    let timer = 0;
    const again = async () => {
      if (!document.hidden) await look();
      if (current) timer = window.setTimeout(() => void again(), downloading ? 1000 : 5000);
    };
    void again();
    return () => { current = false; clearTimeout(timer); };
  }, [look, downloading]);
  if (!view) return error ? <Note tone="bad">{error}</Note> : null;
  // It ends when everything is there; the page shows how far it is.
  const run = (job: () => Promise<unknown>) => {
    setError('');
    job().then(onChange, (e) => { if (e !== 'Stopped.') setError(api.errorText(e)); }).finally(() => void look());
    setTimeout(() => void look(), 300);
  };
  const name = (id: string) => (id === 'engine' ? 'Stable Diffusion, the engine' : view.sets.find((s) => s.id === id)?.name ?? id);
  return (
    <Card title="Pictures and videos, with Stable Diffusion" side={view.running && <span className="text-[13px] text-good">● Running</span>}>
      <p className="mb-2 text-muted">The Hub makes pictures and short videos by itself, no other program needed. Do you have ComfyUI? Then add it under Providers: it can do more.</p>
      {error && <Note tone="bad"><span className="whitespace-pre-wrap">{error}</span></Note>}
      {view.jobs.length > 0 && <div className="my-2 flex flex-col gap-2">{view.jobs.map((j) => <Progress key={j.id} job={{ ...j, id: name(j.id) }} onCancel={() => void api.paintCancel(j.id).then(look)} />)}</div>}
      <ul>
        {view.sets.map((s) => {
          const [fit, tone] = FITS[s.fit];
          return (
            <li key={s.id} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
              <span className="min-w-0 flex-1"><b>{s.name}</b><span className="block text-[13px] text-muted">{s.good_for} {s.license}. <Link url={s.page}>About it</Link></span></span>
              <span className={cx('w-40 text-right text-[13px]', { good: 'text-good', warn: 'text-warn', bad: 'text-bad' }[tone])}>{fit}</span>
              {s.missing === 0 ? <span className="w-36 text-right"><b className="text-good">✓ There</b><Button look="quiet" aria-label={`Delete ${s.name}`} onClick={() => setDeleting(s)}>Delete</Button></span>
                : <Button className="w-36" aria-label={`Get ${s.name}`} disabled={downloading || s.fit === 'too_big'} onClick={() => run(() => api.paintGet(s.id))}>Get, {gigabytes(s.missing + view.engine)}</Button>}
            </li>
          );
        })}
      </ul>
      <p className="mt-2 text-[13px] text-muted">Your own Stable Diffusion checkpoints (1.5 and XL, .safetensors) work too: put them in <span className="select-text">{view.folder}</span>, folder checkpoints.</p>
      <details className="mt-2"><summary className="cursor-pointer text-[13px] text-muted">Versions of the engine</summary>
        <ul>{view.builds.map((b) => (
          <li key={b.id} className="flex items-center gap-3 border-t border-line py-2">
            <span className="flex-1">{BUILDS[b.id] ?? b.id}{b.suits && <span className="ml-2 text-[13px] text-good">suits this computer</span>}</span>
            <span className="text-[13px] text-muted">{download(b.size)}</span>
            {view.installed === b.id ? <b className="w-24 text-right text-accent">★ In use</b> : <Button className="w-24" disabled={downloading} onClick={() => run(() => api.paintInstall(b.id))}>Download</Button>}
          </li>
        ))}</ul>
      </details>
      {deleting && <Confirm title={`Delete ${deleting.name}?`} text="Its files are deleted from this computer. What another model here needs stays. You can download it again." action="Delete" onClose={() => setDeleting(null)}
        onConfirm={async () => { await api.paintDelete(deleting.id); onChange(); await look(); }} />}
    </Card>
  );
}
