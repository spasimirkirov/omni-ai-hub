import { Blocks, BookOpen, ChartColumn, ChevronDown, Coffee, Download, FlaskConical, Gauge, House, Link2, Settings, Wrench } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { listen } from '@tauri-apps/api/event';
import { Component, useCallback, useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import * as api from './api.ts';
import logo from '../../src-tauri/icons/128x128.png';
import Connections from './screens/Connections.tsx';
import DownloadsScreen from './screens/Downloads.tsx';
import { useDownloads } from './working.ts';
import Handbook from './screens/Handbook.tsx';
import Home from './screens/Home.tsx';
import Ability from './screens/Ability.tsx';
import type { Wanted } from './screens/Playground.tsx';
import Playground from './screens/Playground.tsx';
import Providers from './screens/Providers.tsx';
import SettingsScreen from './screens/Settings.tsx';
import StatusScreen from './screens/Status.tsx';
import Tools from './screens/Tools.tsx';
import Usage from './screens/Usage.tsx';
import Welcome from './screens/Welcome.tsx';
import { ABILITIES, can, choices, inUse, RARE, SERVICE_LABELS } from './logic.ts';
import type { Place } from './state.tsx';
import { HubProvider, useHub } from './state.tsx';
import Asking from './Asking.tsx';
import { goingOn } from './downloads.ts';
import { DoingNow } from './Doings.tsx';
import Update from './Update.tsx';
import { ABILITY_ICONS } from './icons.tsx';
import type { Service } from './types.ts';
import { Button, cx } from './ui.tsx';

const FIRST: [Place, string, LucideIcon][] = [['home', 'Home', House], ['play', 'Playground', FlaskConical], ['providers', 'Providers', Blocks], ['handbook', 'Handbook', BookOpen]];
const LAST: [Place, string, LucideIcon][] = [['connections', 'Connections', Link2], ['tools', 'Tools', Wrench], ['downloads', 'Downloads', Download], ['usage', 'Usage', ChartColumn], ['status', 'Status', Gauge], ['settings', 'Settings', Settings]];

function Item({ here, onClick, name, about, icon: Icon }: { here: boolean; onClick: () => void; name: string; about?: string; icon: LucideIcon }) {
  return (
    <button type="button" aria-current={here ? 'page' : undefined} onClick={onClick}
      className={cx('flex h-8 shrink-0 items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] transition', here ? 'bg-accent-soft text-accent' : 'hover:bg-raised')}>
      <Icon size={15} aria-hidden className={cx('shrink-0', !here && 'text-muted')} />
      <span className={cx('shrink-0', here && 'font-semibold')}>{name}</span>
      {about !== undefined && <span className={cx('min-w-0 flex-1 truncate text-right text-[11px]', about ? 'text-muted' : 'text-muted/60')} title={about || 'Nothing chosen'}>{about || '–'}</span>}
    </button>
  );
}

/** With how far it is, while something is being downloaded. */
function DownloadsItem({ here, onClick }: { here: boolean; onClick: () => void }) {
  const far = goingOn(useDownloads() ?? []);
  return <Item icon={Download} here={here} onClick={onClick} name="Downloads" {...(far && { about: far })} />;
}

const Title = ({ children }: { children: ReactNode }) => <p className="px-2.5 pt-3 pb-1 text-[10px] font-semibold tracking-wider text-muted/80 uppercase">{children}</p>;

/** One menu for each thing a model can do, with the model that does it now. */
function Abilities({ place, go }: { place: Place; go: (p: Place) => void }) {
  const { all } = useHub();
  const [more, setMore] = useState(false);
  const rare = more || (RARE as Place[]).includes(place);
  const item = (a: Service) => {
    const chosen = inUse(all.uses, a)[0] ?? '';
    // A chat model that sees nothing does not stand in for vision.
    const able = choices(all.providers, []).some((c) => c.id === chosen && can(c.services, a));
    const id = able ? chosen : '';
    return <Item key={a} here={a === place} onClick={() => go(a)} name={SERVICE_LABELS[a]} icon={ABILITY_ICONS[a]} about={id.slice(id.lastIndexOf('/') + 1)} />;
  };
  return (
    <div className="flex flex-col gap-0.5">
      <Title>Models in use</Title>
      {ABILITIES.map(item)}
      {rare ? RARE.map(item) : <button type="button" className="flex items-center h-8 shrink-0 gap-2.5 px-2.5 text-left text-[13px] text-muted hover:text-ink" onClick={() => setMore(true)}><ChevronDown size={15} aria-hidden />More…</button>}
    </div>
  );
}

/** A screen that breaks says so and leaves the rest of the window working. */
class Safe extends Component<{ children: ReactNode }, { broken: boolean }> {
  state = { broken: false };
  static getDerivedStateFromError = () => ({ broken: true });
  render() {
    if (!this.state.broken) return this.props.children;
    return (
      <div role="alert" className="flex flex-col items-start gap-3 p-6">
        <p>This screen could not be shown. Your providers and programs are not affected.</p>
        <Button onClick={() => this.setState({ broken: false })}>Try again</Button>
      </div>
    );
  }
}

function Frame({ place, wanted, go, program }: { place: Place; wanted: Wanted; go: (p: Place) => void; program: { id: string; n: number } | null }) {
  const { all } = useHub();
  if (!all.welcomed) return <main className="h-full overflow-auto"><Safe><Welcome /></Safe></main>;
  return (
    <div className="grid h-full grid-cols-[232px_minmax(0,1fr)]">
      <nav aria-label="Main" className="flex min-h-0 flex-col border-r border-line bg-panel p-3">
        <div className="flex items-center gap-2 px-2 pt-0.5 pb-3 text-[15px] font-bold"><img src={logo} alt="" className="size-6" />Omni AI Hub</div>
        {/* Only the menus scroll: what is below them always stays in sight. */}
        <div className="thin -mr-2 flex min-h-0 flex-1 flex-col gap-0.5 overflow-auto pr-2">
        {FIRST.map(([id, name, icon]) => <Item key={id} icon={icon} here={id === place} onClick={() => go(id)} name={name} />)}
        <Abilities place={place} go={go} />
        <Title>Manage</Title>
        {LAST.map(([id, name, icon]) => id === 'downloads' ? <DownloadsItem key={id} here={id === place} onClick={() => go(id)} /> : <Item key={id} icon={icon} here={id === place} onClick={() => go(id)} name={name} />)}
        </div>
        <div className="pt-3"><Update /></div>
        <DoingNow />
        <div className="px-2 text-[12px] text-muted">
          <span className={all.running ? 'text-good' : 'text-bad'} aria-hidden>● </span>
          {all.running ? `Running on port ${all.port}` : 'Not running'}
          {` · ${all.version}`}
        </div>
        <button type="button" title="Free and open source. If you like it, you can treat its maker on Ko-fi." onClick={() => void api.openLink('https://ko-fi.com/skirov')}
          className="mt-1 flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-[12px] text-muted hover:text-ink"><Coffee size={14} aria-hidden />Buy me a coffee</button>
        {/* The window's ✕ only hides it: this one ends it. */}
        <Button className="mt-2 w-full" title={all.stays ? 'Ends the app and its gateway. The ✕ of the window only hides it.' : undefined}
          onClick={() => void api.quit()}>Close Omni AI Hub</Button>
      </nav>
      <main className={cx('min-h-0 overflow-auto', place !== 'play' && '[scrollbar-gutter:stable]')}>
        <Safe key={place}>
          {place === 'home' && <Home />}
          {place === 'handbook' && <Handbook />}
          {place === 'providers' && <Providers wanted={wanted?.kind ?? null} chosen={wanted?.preset} />}
          {[...ABILITIES, ...RARE].map((a) => a === place && <Ability key={a} ability={a} />)}
          {place === 'connections' && <Connections key={program?.n} program={program?.id ?? null} />}
          {place === 'tools' && <Tools />}
          {place === 'downloads' && <DownloadsScreen />}
          {place === 'usage' && <Usage />}
          {place === 'status' && <StatusScreen />}
          {place === 'settings' && <SettingsScreen />}
        </Safe>
        {/* Stays alive: an answer that is being written goes on while you look elsewhere. */}
        <div hidden={place !== 'play'} className="h-full"><Safe><Playground wanted={wanted} visible={place === 'play'} /></Safe></div>
      </main>
    </div>
  );
}

export default function App() {
  const [place, setPlace] = useState<Place>('home');
  const [wanted, setWanted] = useState<Wanted>(null);
  const [program, setProgram] = useState<{ id: string; n: number } | null>(null);
  const go = useCallback((to: Place, kind?: Service, preset?: string) => {
    setWanted(kind ? { kind, ...(preset && { preset }) } : null);
    setProgram(null);
    setPlace(to);
  }, []);
  // A program asked for its own page.
  useEffect(() => {
    const heard = listen<string | null>('open', ({ payload }) => {
      if (!payload) return;
      setProgram((before) => ({ id: payload, n: (before?.n ?? 0) + 1 }));
      setPlace('connections');
    });
    return () => void heard.then((stop) => stop());
  }, []);
  return <HubProvider go={go}><Frame place={place} wanted={wanted} go={go} program={program} /><Asking /></HubProvider>;
}
