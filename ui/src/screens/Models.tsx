import { useState } from 'react';
import * as api from '../api.ts';
import { choices, SERVICE_LABELS } from '../logic.ts';
import { useHub } from '../state.tsx';
import type { Alias, Service } from '../types.ts';
import { Button, Card, Chips, Confirm, Copy, Field, Input, Modal, ModelSelect, Note, Screen, Select } from '../ui.tsx';

function AliasEditor({ alias, onClose }: { alias: Alias | null; onClose: () => void }) {
  const { all, reload } = useHub();
  const [name, setName] = useState(alias?.name ?? '');
  const [spread, setSpread] = useState(alias?.spread ?? false);
  const [targets, setTargets] = useState(alias?.targets ?? []);
  const [error, setError] = useState('');
  const options = choices(all.providers, []);
  const move = (i: number, by: number) => {
    const next = [...targets];
    const [moved] = next.splice(i, 1);
    if (moved) next.splice(i + by, 0, moved);
    setTargets(next);
  };
  const save = () => api.saveAlias(alias?.name ?? null, { name, spread, targets }).then(async () => { await reload(); onClose(); }, (e) => setError(api.errorText(e)));
  return (
    <Modal title={alias ? `Change “${alias.name}”` : 'New name'} onClose={onClose} wide>
      <form className="flex flex-col gap-4" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <Field label="Name" hint="What your programs ask for, such as fast, smart, or the name a program insists on.">{(id) => <Input id={id} autoFocus value={name} onChange={(e) => setName(e.target.value)} />}</Field>
        <div>
          <p className="mb-1 font-medium">Models behind it</p>
          <ol className="flex flex-col gap-1.5">
            {targets.map((t, i) => (
              <li key={t.model} className="flex items-center gap-2 rounded-lg border border-line px-3 py-1.5">
                <span className="text-muted">{spread ? '•' : `${i + 1}.`}</span>
                <span className="min-w-0 flex-1 truncate">{t.model}</span>
                {options.some((o) => o.id === t.model) ? <Chips services={options.find((o) => o.id === t.model)!.services} /> : <span className="text-[13px] text-warn">! missing, skipped</span>}
                {spread && <Input aria-label={`Share of ${t.model}`} type="number" min={1} max={100} className="!w-20" value={t.weight}
                  onChange={(e) => setTargets(targets.map((x, n) => (n === i ? { ...x, weight: Math.min(100, Math.max(1, Number(e.target.value) || 1)) } : x)))} />}
                {!spread && <><Button look="quiet" aria-label={`Move ${t.model} up`} disabled={i === 0} onClick={() => move(i, -1)}>↑</Button>
                  <Button look="quiet" aria-label={`Move ${t.model} down`} disabled={i === targets.length - 1} onClick={() => move(i, 1)}>↓</Button></>}
                <Button look="quiet" aria-label={`Remove ${t.model}`} onClick={() => setTargets(targets.filter((_, n) => n !== i))}>✕</Button>
              </li>
            ))}
          </ol>
          <div className="mt-2"><ModelSelect label="Add a model" empty="Add a model…" value="" options={options.filter((o) => !targets.some((t) => t.model === o.id))} onChange={(model) => model && setTargets([...targets, { model, weight: 1 }])} /></div>
        </div>
        <Field label="When several can answer" hint={spread ? 'Each request goes to one of them, more often to those with a bigger share.' : 'The first answers. When it fails, the next one does.'}>
          {(id) => <Select id={id} value={spread ? 'spread' : 'order'} onChange={(e) => setSpread(e.target.value === 'spread')}><option value="order">In this order</option><option value="spread">Spread the requests</option></Select>}
        </Field>
        <p className="text-[13px] text-muted">A chat request that timed out at one provider may be billed there and at the next. Pictures, voices and videos are never repeated that way.</p>
        {error && <Note tone="bad">{error}</Note>}
        <div className="flex justify-end gap-2"><Button onClick={onClose}>Cancel</Button><Button look="main" type="submit" disabled={!name.trim() || !targets.length}>Save</Button></div>
      </form>
    </Modal>
  );
}

export default function Models() {
  const { all, reload, go } = useHub();
  const [editing, setEditing] = useState<Alias | 'new' | null>(null);
  const [deleting, setDeleting] = useState<Alias | null>(null);
  const [search, setSearch] = useState('');
  const [kind, setKind] = useState<Service | ''>('');
  const models = choices(all.providers, [], kind || undefined).filter((m) => m.id.toLowerCase().includes(search.toLowerCase()));
  return (
    <Screen title="Models" about="What your programs can choose from. More models are turned on in Providers.">
      <Card title="Your own names" side={<Button look="main" onClick={() => setEditing('new')} disabled={!all.providers.length}>New name</Button>}>
        {!all.aliases.length && <p className="text-muted">Give a model a short name, or put several behind one name, so another answers when the first fails.</p>}
        {all.aliases.map((a) => (
          <div key={a.name} className="flex items-center gap-3 border-t border-line py-2 first:border-0">
            <b className="shrink-0">{a.name}</b>
            <span className="min-w-0 flex-1 truncate text-muted">{a.targets.map((t) => t.model).join(a.spread ? ' + ' : ' → ')}</span>
            <Copy text={a.name} look="quiet" />
            <Button look="quiet" onClick={() => setEditing(a)}>Change</Button>
            <Button look="quiet" onClick={() => setDeleting(a)}>Delete</Button>
          </div>
        ))}
      </Card>
      <Card title={`Models that are on (${models.length})`} side={<Button onClick={() => go('providers')}>Turn on more</Button>}>
        <div className="mb-2 flex gap-2">
          <Input aria-label="Search models" placeholder="Search" value={search} onChange={(e) => setSearch(e.target.value)} />
          <Select aria-label="Kind" className="!w-44" value={kind} onChange={(e) => setKind(e.target.value as Service | '')}>
            <option value="">Every kind</option>{all.services.map((s) => <option key={s} value={s}>{SERVICE_LABELS[s]}</option>)}
          </Select>
        </div>
        <ul>{models.map((m) => (
          <li key={m.id} className="flex items-center gap-3 border-t border-line py-1.5">
            <span className="min-w-0 flex-1 truncate" title={m.id}>{m.id}</span><Chips services={m.services} /><Copy text={m.id} look="quiet" />
          </li>
        ))}</ul>
      </Card>
      {editing && <AliasEditor alias={editing === 'new' ? null : editing} onClose={() => setEditing(null)} />}
      {deleting && <Confirm title={`Delete “${deleting.name}”?`} text="Programs that ask for this name get an error until they use another one." action="Delete" onClose={() => setDeleting(null)}
        onConfirm={async () => { await api.deleteAlias(deleting.name); await reload(); }} />}
    </Screen>
  );
}
