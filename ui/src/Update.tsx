import { ArrowUpCircle } from 'lucide-react';
import { useState } from 'react';
import * as api from './api.ts';
import { downloaded } from './logic.ts';
import { useHub } from './state.tsx';
import { Button, Link, Modal, Note } from './ui.tsx';

/** The button that appears when there is a newer version, and what happens after it. */
export default function Update({ narrow }: { narrow?: boolean }) {
  const { all } = useHub();
  const [open, setOpen] = useState(false);
  const [progress, setProgress] = useState<{ part: number | null; text: string } | null>(null);
  const [error, setError] = useState('');
  const update = all.update;
  if (!update) return null;
  const install = async () => {
    setError('');
    setProgress(downloaded(0, 0));
    await api.installUpdate((done, total) => setProgress(downloaded(done, total))).catch((e) => setError(api.errorText(e)));
    setProgress(null);
  };
  return (
    <>
      {narrow ? <Button look="main" className="mb-2 h-8 w-10 !p-0" title={`New version available: ${update.version}`} onClick={() => setOpen(true)}><ArrowUpCircle size={17} aria-hidden /><span className="sr-only">New version available</span></Button> : <Button look="main" className="mb-3 w-full flex-col !gap-0" onClick={() => setOpen(true)}><span>New version available</span><span className="text-[12px] font-normal">{update.version} · Update now</span></Button>}
      {open && (
        <Modal title={`Omni AI Hub ${update.version} is ready`} onClose={() => { if (!progress) setOpen(false); }}>
          <p className="mb-2">You have {all.version}. <Link url={update.page}>What is new</Link></p>
          <p className="mb-4 text-muted">
            {update.installs
              ? 'The app downloads it, closes, installs it and opens again. Programs that use your models wait until then. Your keys and setup stay.'
              : 'This copy was not installed, so it cannot replace itself. Download the new one from its page.'}
          </p>
          {progress && (
            <div className="mb-4">
              <progress className="w-full accent-accent" aria-label="Download" max={1} value={progress.part ?? undefined} />
              <p className="text-[13px] text-muted">{progress.text}</p>
            </div>
          )}
          {error && <Note tone="bad">{error}</Note>}
          <div className="mt-4 flex justify-end gap-2">
            <Button disabled={!!progress} onClick={() => setOpen(false)}>Later</Button>
            {update.installs
              ? <Button look="main" data-first busy={!!progress} onClick={() => void install()}>Update now</Button>
              : <Button look="main" data-first onClick={() => void api.openLink(update.page)}>Open the page</Button>}
          </div>
        </Modal>
      )}
    </>
  );
}
