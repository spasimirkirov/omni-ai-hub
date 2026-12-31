import { Play, Plus, Star } from 'lucide-react';
import { useState } from 'react';
import * as api from '../api.ts';
import type { AbilityLine } from '../logic.ts';
import { abilityLines, can, choices, couldDo, inUse, SERVICE_LABELS } from '../logic.ts';
import { ABILITY_ICONS } from '../icons.tsx';
import { LanguageVoices } from '../LanguageVoices.tsx';
import { useHub } from '../state.tsx';
import type { Service } from '../types.ts';
import { AllSwitches, DataTable } from '../Table.tsx';
import { Button, Card, Confirm, cx, Field, Input, Mark, Modal, ModelSelect, Note, Screen, Toast, Toggle, useSwitched } from '../ui.tsx';

const ABOUT: Record<Service, string> = {
  chat: 'Who talks with you in your programs.', vision: 'Who looks at the pictures your programs send.', reasoning: '',
  images: 'Who makes pictures.', tts: 'Who speaks.', stt: 'Who listens and writes down what was said.',
  decision: 'Who makes the small, quick decisions of your programs. A small and fast model is enough.',
  embeddings: 'Who compares texts by their meaning, for searching in documents and memories.', rerank: 'Who puts search results in the best order.',
  video: 'Who makes videos. One can cost a few dollars, so nobody is ever chosen for you.',
};
const Place = ({ local }: { local: boolean }) =>
  <span className={cx('rounded-full px-2 py-0.5 text-[12px]', local ? 'bg-good/10 text-good' : 'bg-raised text-muted')}>{local ? 'local' : 'online'}</span>;

/** The one in use is being turned off: who answers from now on? */
function TakesOver({ line, others, onChoose, onClose }: { line: AbilityLine; others: AbilityLine[]; onChoose: (id: string) => void; onClose: () => void }) {
  const [next, setNext] = useState(others[0]?.id ?? '');
  return (
    <Modal title={`Turn off ${line.name}?`} onClose={onClose}>
      <Field label="Your programs use it now. Who takes over?">{(id) => (
        <ModelSelect id={id} label="Who takes over" empty="Nobody" value={next} onChange={setNext}
          options={others.map((o) => ({ id: o.id, label: o.name, group: o.provider, services: o.services }))} />
      )}</Field>
      {!next && <p className="mt-2 text-warn">! Programs get an error until you choose one.</p>}
      <div className="mt-4 flex justify-end gap-2"><Button onClick={onClose}>Cancel</Button><Button look="main" onClick={() => onChoose(next)}>Turn it off</Button></div>
    </Modal>
  );
}

export default function Ability({ ability }: { ability: Service }) {
  const { all, presets, reload, go } = useHub();
  const [search, setSearch] = useState('');
  const [error, setError] = useState('');
  const [leaving, setLeaving] = useState<AbilityLine | null>(null);
  const [turnOff, setTurnOff] = useState<string[] | null>(null);
  const label = SERVICE_LABELS[ability];
  const chosen = inUse(all.uses, ability);
  const own = (all.uses[ability] ?? []).length > 0;
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const { all: lines, shown, tabs, tab } = useSwitched(abilityLines(all.providers, ability), ability,
    (l) => words.every((w) => `${l.id} ${l.provider}`.toLowerCase().includes(w)));
  // A chat model that decides is switched in Chat.
  const borrowed = (l: AbilityLine) => !l.services.includes(ability);
  const mute = couldDo(all.providers, presets, ability);
  const first = lines.find((l) => l.id === chosen[0]);
  const backup = own ? chosen[1] ?? '' : '';
  // Voices: the Hub itself falls back to Pocket TTS, or to Piper (routing.rs, or_spare).
  const spareOf = (preset: string) => lines.find((l) => l.on && l.id !== chosen[0] && all.providers.some((p) => p.preset === preset && l.id.startsWith(`${p.id}/`)));
  const spare = ability === 'tts' ? spareOf('pocket') ?? spareOf('piper') : undefined;
  const run = (job: () => Promise<unknown>) => job().then(() => setError(''), (e) => setError(api.errorText(e))).then(reload);
  const turnOn = (l: AbilityLine) => api.switchModel(ability, l.id, true, l.services);
  const every = (ids: string[], on: boolean) => {
    if (!on && own && ids.includes(chosen[0]!)) setTurnOff(ids);
    else void run(() => api.switchModels(ability, ids, on));
  };
  const use = (l: AbilityLine) => run(async () => {
    if (!l.on) await turnOn(l);
    await api.useModel(ability, [l.id, ...(own ? chosen.slice(1) : [])]);
  });
  const flip = (l: AbilityLine, on: boolean) => {
    if (!on && own && l.id === chosen[0]) setLeaving(l);
    else void run(() => (on ? turnOn(l) : api.switchModel(ability, l.id, false, [])));
  };
  const leave = (l: AbilityLine, next: string) => {
    setLeaving(null);
    void run(async () => {
      await api.useModel(ability, [next, ...chosen.slice(1)].filter((id, i, list) => id && id !== l.id && list.indexOf(id) === i));
      await api.switchModel(ability, l.id, false, []);
    });
  };
  const Icon = ABILITY_ICONS[ability];
  // Free and here first: the quickest way to begin.
  const order = ['own', 'unofficial', 'local', 'cloud'];
  const addable = presets.filter((p) => order.includes(p.category) && p.services.includes(ability) && !all.providers.some((x) => x.preset === p.id))
    .sort((a, b) => order.indexOf(a.category) - order.indexOf(b.category) || a.services.length - b.services.length).slice(0, 6);
  const blind = ability === 'vision' && !own && !!chosen[0] && !first;
  return (
    <Screen title={label} about={ABOUT[ability]}>
      {error && <Toast onClose={() => setError('')}>{error}</Toast>}
      {lines.length > 0 && <Card>
        <div className="flex flex-wrap items-center gap-x-6 gap-y-4">
          <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-accent-soft text-accent"><Icon size={22} aria-hidden /></span>
          <div className="min-w-[240px] flex-1">
            {/* One line, whatever it says: the page below must not move. */}
            <p className="flex h-6 items-center gap-2 text-[13px] text-muted">{first ? (own ? 'In use' : 'In use, the same as for Chat') : 'Press Use beside a model below'}
              {first && (backup && !lines.find((l) => l.id === backup)?.local && first.local ? <span className="text-warn">! If it fails, what you say goes out to the internet.</span>
                : own && (ability === 'vision' || ability === 'decision') && <Button look="quiet" className="!px-1 !py-0" onClick={() => void run(() => api.useModel(ability, []))}>Use the same as for Chat</Button>)}
            </p>
            {first ? <p className="flex flex-wrap items-center gap-x-2.5 text-[18px] font-semibold">{first.name}<span className="text-[13px] font-normal text-muted">{first.provider}</span><Place local={first.local} /></p>
              : <p className="text-[18px] font-semibold text-warn">{blind ? 'The model for Chat does not see pictures' : 'Nobody'}</p>}
          </div>
          {(
            <div className={cx('flex items-center gap-3', !(own && first) && 'invisible')}>
              <label htmlFor="backup" className="text-[13px] text-muted">If it fails</label>
              <div className="w-64"><ModelSelect id="backup" label="If it fails" empty={spare ? `${spare.provider}, by itself` : 'Nobody else'} value={backup} onChange={(next) => void run(() => api.useModel(ability, [chosen[0]!, ...(next ? [next] : [])]))}
                options={choices(all.providers, []).filter((c) => can(c.services, ability) && c.id !== chosen[0] && (c.id !== spare?.id || c.id === backup))} /></div>
            </div>
          )}
          <Button look="main" disabled={!lines.some((l) => l.on)} onClick={() => go('play', ability)}><Play size={15} aria-hidden />Try it</Button>
        </div>
      </Card>}
      {ability === 'tts' && first && <LanguageVoices model={first.id} />}
      {ability === 'chat' && first && <Card>
        <div className="flex flex-wrap items-center gap-3">
          <label htmlFor="compact" className="min-w-[240px] flex-1"><b className="block">Who shortens long chats</b><span className="text-[13px] text-muted">When a chat gets too long, its older part is summed up. A small, quick model is enough.</span></label>
          <div className="w-72"><ModelSelect id="compact" label="Who shortens long chats" empty="The same as for Chat" value={all.uses.compact?.[0] ?? ''} onChange={(next) => void run(() => api.useModel('compact', next ? [next] : []))}
            options={choices(all.providers, []).filter((c) => can(c.services, 'chat'))} /></div>
        </div>
      </Card>}
      {!lines.length && (
        <section>
          <div className="mb-5 flex items-center gap-4">
            <span className="grid size-12 shrink-0 place-items-center rounded-2xl bg-accent-soft text-accent"><Icon size={22} aria-hidden /></span>
            <div><h2 className="text-[17px] font-semibold">Choose who does it</h2><p className="text-muted">{mute.length ? 'None of the models you have turned on in Providers does this.' : 'None of your providers has a model for this yet. Add one of these:'}</p></div>
          </div>
          {mute.length > 0 && <div className="mb-6"><Note side={<Button look="main" onClick={() => go('providers')}>Open Providers</Button>}>{mute.map((p) => p.name).join(', ')} may have models for this. Turn on those you want in the Hub there, and they come here.</Note></div>}
          <div className="grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-3">
            {addable.map((p) => (
              <button key={p.id} type="button" onClick={() => go('providers', ability, p.id)} className="group flex items-start gap-3 rounded-2xl border border-line bg-panel p-5 text-left transition hover:border-accent">
                <Mark name={p.name} />
                <span className="min-w-0 flex-1"><b>{p.name}</b><span className="ml-2 text-[12px] text-good">{p.category === 'cloud' ? '' : p.category === 'unofficial' ? 'free, online' : 'on this computer'}</span><span className="mt-0.5 block text-[13px] text-muted">{p.description}</span></span>
                <Plus size={18} aria-hidden className="shrink-0 text-muted group-hover:text-accent" />
              </button>
            ))}
          </div>
          <Button look="quiet" className="mt-3 !px-0" onClick={() => go('providers', ability)}>Show all providers for this</Button>
        </section>
      )}
      {lines.length > 0 && <Card title="Models that can do it" side={<Button onClick={() => go('providers', ability)}><Plus size={15} aria-hidden />Add a provider</Button>}>
        <p className="-mt-1 mb-3 text-[13px] text-muted">These are the models you turned on in Providers. The switch says whether the Playground and your programs see one. The one in use answers when a program names no model.</p>
        <div className="mb-3 flex flex-wrap items-center gap-2">
          {tabs}
          <Input aria-label="Search models" placeholder="Search by name or provider" className="!w-auto min-w-40 flex-1" value={search} onChange={(e) => setSearch(e.target.value)} />
          <AllSwitches rows={shown.filter((l) => !borrowed(l))} onSwitch={every} />
        </div>
        <DataTable id={`ability-${ability}`} label="Models that can do it" rows={shown} keyOf={(l) => l.id} of={`${ability} ${tab} ${search}`} empty="Nothing here. Look under another tab."
          mark={(l) => (l.id === chosen[0] ? 'bg-accent-soft/40' : !l.on && 'opacity-75')} columns={[
            { id: 'on', title: 'Seen', className: 'w-20', cell: (l) => (borrowed(l) ? <span className="text-[12px] text-muted">as in Chat</span> : <Toggle label={`${l.id} for the Playground and programs`} on={l.on} onChange={(on) => flip(l, on)} />) },
            { id: 'name', title: 'Model', by: (l) => l.name.toLowerCase(), cell: (l) => <span className={cx('block truncate', l.id === chosen[0] && 'font-semibold')} title={l.id}>{l.name}{l.free && <span className="ml-2 text-[12px] text-good">free</span>}</span> },
            { id: 'provider', title: 'Provider', by: (l) => l.provider.toLowerCase(), className: 'w-1/4', cell: (l) => <span className="flex items-center gap-2 text-[13px] text-muted"><span className="@max-[700px]:hidden"><Mark name={l.provider} /></span><span className="truncate">{l.provider}</span></span> },
            { id: 'place', title: 'Where', by: (l) => (l.local ? 0 : 1), className: 'w-24 @max-[700px]:hidden', cell: (l) => <Place local={l.local} /> },
            { id: 'use', title: 'Who answers', right: true, className: 'w-36', cell: (l) => (l.id === chosen[0] ? <b className="inline-flex h-8 items-center gap-1.5 text-accent"><Star size={15} fill="currentColor" aria-hidden />In use</b> : <Button className="!py-1" aria-label={`Use ${l.id}`} onClick={() => void use(l)}>Use</Button>) },
          ]} />
      </Card>}
      {turnOff && <Confirm title={`Turn off ${turnOff.length} models?`} action="Turn them off" text={`${first?.name ?? 'The one in use'} is among them. Until you choose another, programs that ask for ${label} get an error.`}
        onClose={() => setTurnOff(null)} onConfirm={async () => { await api.switchModels(ability, turnOff, false); await reload(); }} />}
      {leaving && <TakesOver line={leaving} others={lines.filter((l) => l.on && l.id !== leaving.id).sort((a, b) => Number(b.id === backup) - Number(a.id === backup))} onClose={() => setLeaving(null)} onChoose={(next) => leave(leaving, next)} />}
    </Screen>
  );
}
