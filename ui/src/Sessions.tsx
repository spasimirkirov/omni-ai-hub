import { Pencil, Plus, Trash2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { ChatEntry } from './types.ts';
import { Button, Confirm, cx, Field, Input, Modal } from './ui.tsx';

/** Said by the Library to the chats and to the studio, which stay alive behind it. */
type Said = { what: 'open' | 'deleted'; id: string; chat: boolean };
export const tellSession = (what: Said['what'], { id, chat }: { id: string; chat: boolean }) => window.dispatchEvent(new CustomEvent<Said>('session', { detail: { what, id, chat } }));
export function useSession(chat: boolean, then: (what: Said['what'], id: string) => void) {
  const now = useRef(then);
  now.current = then;
  useEffect(() => {
    const hear = (e: Event) => { const said = (e as CustomEvent<Said>).detail; if (said.chat === chat) now.current(said.what, said.id); };
    window.addEventListener('session', hear);
    return () => window.removeEventListener('session', hear);
  }, [chat]);
}

/** One without a name is called by its start. */
export function titleOf({ id, name }: Pick<ChatEntry, 'id' | 'name'>): string {
  if (name) return name;
  // 261230140512, or 2026-12-30_14-05-12 as it was before.
  const [day, time] = /^\d{12}$/.test(id) ? [`20${id.slice(0, 2)}-${id.slice(2, 4)}-${id.slice(4, 6)}`, `${id.slice(6, 8)}-${id.slice(8, 10)}`] : id.split('_');
  const at = new Date(`${day}T${time?.replaceAll('-', ':')}`);
  return Number.isNaN(at.getTime()) ? 'New' : at.toLocaleString('en-US', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false });
}

function Rename({ entry, one, onDone }: { entry: ChatEntry; one: string; onDone: (name: string | null) => void }) {
  const [name, setName] = useState(entry.name);
  return (
    <Modal title={`Rename the ${one}`} onClose={() => onDone(null)}>
      <form onSubmit={(e) => { e.preventDefault(); if (name.trim()) onDone(name.trim().slice(0, 100)); }}>
        <Field label="Name">{(id) => <Input id={id} autoFocus value={name} onChange={(e) => setName(e.target.value)} />}</Field>
        <div className="mt-4 flex justify-end gap-2"><Button onClick={() => onDone(null)}>Cancel</Button><Button look="main" type="submit" disabled={!name.trim()}>Rename</Button></div>
      </form>
    </Modal>
  );
}

/** The column on the left of the chats and of the studio. `gone`: what deleting one means. */
export default function SessionList({ label, add, one, foot, gone, list, here, busy, onNew, onOpen, onRename, onDelete, news }: {
  label: string; add: string; one: string; foot: string; gone: string; list: ChatEntry[]; here: string; busy: boolean;
  onNew: () => void; onOpen: (id: string) => void; onRename: (id: string, name: string) => void; onDelete: (id: string) => Promise<void>;
  /** Something was made in these since they were looked at. */ news?: ReadonlySet<string>;
}) {
  const [dialog, setDialog] = useState<{ kind: 'rename' | 'delete'; entry: ChatEntry } | null>(null);
  return (
    <aside className="flex min-h-0 flex-col gap-2 border-r border-line p-2">
      <Button className="w-full !py-1.5" disabled={busy} onClick={onNew}><Plus size={16} aria-hidden />{add}</Button>
      <ul aria-label={label} className="min-h-0 flex-1 overflow-auto">
        {list.map((c) => {
          const name = titleOf(c);
          return (
            <li key={c.id} className={cx('group flex items-center rounded-lg pr-1', c.id === here ? 'bg-accent-soft' : 'hover:bg-raised')}>
              <button type="button" disabled={busy} aria-current={c.id === here} title={name} onClick={() => onOpen(c.id)}
                className={cx('min-w-0 flex-1 truncate px-2.5 py-1.5 text-left text-[13px]', c.id === here && 'font-semibold text-accent')}>{news?.has(c.id) && <span className="mr-1.5 inline-block size-2 rounded-full bg-accent" role="img" aria-label="Something new" title="Something new" />}{name}</button>
              <span className="flex w-0 overflow-hidden group-focus-within:w-auto group-hover:w-auto">
                <button type="button" className="rounded p-1 text-muted hover:text-ink" disabled={busy} aria-label={`Rename ${name}`} title="Rename" onClick={() => setDialog({ kind: 'rename', entry: c })}><Pencil size={14} aria-hidden /></button>
                <button type="button" className="rounded p-1 text-muted hover:text-bad" disabled={busy} aria-label={`Delete ${name}`} title="Delete" onClick={() => setDialog({ kind: 'delete', entry: c })}><Trash2 size={14} aria-hidden /></button>
              </span>
            </li>
          );
        })}
      </ul>
      <p className="px-1 text-[12px] text-muted">{foot}</p>
      {dialog?.kind === 'rename' && <Rename entry={dialog.entry} one={one} onDone={(name) => { setDialog(null); if (name) onRename(dialog.entry.id, name); }} />}
      {dialog?.kind === 'delete' && <Confirm title={`Delete “${titleOf(dialog.entry)}”?`} text={gone} action="Delete" onClose={() => setDialog(null)} onConfirm={() => onDelete(dialog.entry.id)} />}
    </aside>
  );
}
