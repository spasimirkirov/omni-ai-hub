import { gigabytes } from './live.ts';
import type { Local } from './types.ts';
import { Button, Note } from './ui.tsx';

export const download = (bytes: number) => (bytes < 2 ** 30 ? `${Math.round(bytes / 2 ** 20)} MB` : gigabytes(bytes));

export function Progress({ job, onCancel }: { job: Local['jobs'][number]; onCancel: () => void }) {
  const name = job.id === 'engine' ? 'The engine' : job.id;
  if (job.problem) return <Note tone="bad" side={<Button onClick={onCancel}>OK</Button>}>{name}: {job.problem}</Note>;
  const part = job.size ? Math.min(100, (100 * job.done) / job.size) : 0;
  return (
    <div className="flex items-center gap-3">
      <span className="w-52 truncate" title={name}>{name}</span>
      <div role="progressbar" aria-label={name} aria-valuenow={Math.round(part)} aria-valuemin={0} aria-valuemax={100} className="h-2 flex-1 overflow-hidden rounded-full bg-raised">
        <div className="h-full rounded-full bg-accent" style={{ width: `${part}%` }} />
      </div>
      <span className="w-40 text-right text-[13px] text-muted tabular-nums">{part >= 100 ? 'Checking…' : `${download(job.done)} of ${download(job.size)}`}</span>
      <Button look="quiet" onClick={onCancel}>Stop</Button>
    </div>
  );
}
