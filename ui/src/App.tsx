import { ListTodo, Blocks, BookOpen, ChartColumn, ChevronDown, Coffee, Download, FlaskConical, Gauge, House, Images, Link2, PanelLeftClose, PanelLeftOpen, Power, Settings, Wrench } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import { listen } from '@tauri-apps/api/event';
import { Component, createContext, useCallback, useContext, useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import * as api from './api.ts';
import logo from '../../src-tauri/icons/128x128.png';
import Connections from './screens/Connections.tsx';
import DownloadsScreen from './screens/Downloads.tsx';
import Tasks from './screens/Tasks.tsx';
import { useDownloads } from './working.ts';
import Handbook from './screens/Handbook.tsx';
import Home from './screens/Home.tsx';
import Library from './screens/Library.tsx';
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
import { DoingNow, useDoings } from './Doings.tsx';
import Update from './Update.tsx';
import { WorkMenu } from './WorkMenu.tsx';
import { ABILITY_ICONS } from './icons.tsx';
import type { Service } from './types.ts';
import { Button, cx } from './ui.tsx';

const FIRST: [Place, string, LucideIcon][] = [['home', 'Home', House], ['providers', 'Providers', Blocks], ['play', 'Playground', FlaskConical], ['library', 'Library', Images], ['handbook', 'Handbook', BookOpen]];
const LAST: [Place, string, LucideIcon][] = [['connections', 'Connections', Link2], ['tools', 'Tools', Wrench], ['tasks', 'Active Tasks', ListTodo], ['downloads', 'Downloads', Download], ['usage', 'Usage & Costs', ChartColumn], ['status', 'Hardware Usage', Gauge], ['settings', 'Settings', Settings]];

/** The menu is folded to its pictures. */
const Narrow = createContext(false);

/** In a folded menu the name comes out beside its picture, over everything: the menu scrolls and would cut it. */
function useName(name: string, narrow: boolean) {
  const [at, setAt] = useState<{ top: number; left: number } | null>(null);
  const out = (e: { currentTarget: Element }) => { const { top, height, right } = e.currentTarget.getBoundingClientRect(); setAt({ top: top + height / 2, left: right + 10 }); };
  const away = () => setAt(null);
  return {
    on: narrow ? { 'aria-label': name, onMouseEnter: out, onFocus: out, onMouseLeave: away, onBlur: away } : {},
    label: narrow && at && <span aria-hidden style={at} className="pointer-events-none fixed z-50 -translate-y-1/2 rounded-lg border border-line bg-raised px-2.5 py-1.5 text-[13px] whitespace-nowrap text-ink shadow-xl">{name}</span>,
  };
}

function Item({ here, onClick, name, about, badge, icon: Icon }: { here: boolean; onClick: () => void; name: string; about?: string; badge?: number; icon: LucideIcon }) {
  const narrow = useContext(Narrow);
  const { on, label } = useName(about ? `${name} · ${about}` : name, narrow);
  if (narrow) return (
    <button type="button" aria-current={here ? 'page' : undefined} onClick={onClick} {...on} className={cx('relative grid h-8 w-10 shrink-0 place-items-center rounded-lg transition', here ? 'bg-accent-soft text-accent' : 'text-muted hover:bg-raised hover:text-ink')}>
      <Icon size={17} aria-hidden />{!!badge && <span aria-hidden className="absolute top-0 right-0.5 min-w-4 rounded-full bg-accent px-1 text-center text-[10px] leading-4 font-bold text-bg">{badge}</span>}{label}
    </button>
  );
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

/** With how many go on or wait. */
function TasksItem({ here, onClick }: { here: boolean; onClick: () => void }) {
  const many = useDoings(1000).filter((d) => d.state === 'now').length;
  return <Item icon={ListTodo} here={here} onClick={onClick} name="Active Tasks" {...(many > 0 && { about: String(many), badge: many })} />;
}

const Title = ({ children }: { children: ReactNode }) => useContext(Narrow) ? <hr className="my-2 border-line" /> : <p className="px-2.5 pt-3 pb-1 text-[10px] font-semibold tracking-wider text-muted/80 uppercase">{children}</p>;

/** One menu for each thing a model can do, with the model that does it now. */
function Abilities({ place, go }: { place: Place; go: (p: Place) => void }) {
  const { all } = useHub();
  const [more, setMore] = useState(false);
  const narrow = useContext(Narrow);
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
      {rare ? RARE.map(item) : narrow ? <Item here={false} onClick={() => setMore(true)} name="More…" icon={ChevronDown} /> : <button type="button" className="flex items-center h-8 shrink-0 gap-2.5 px-2.5 text-left text-[13px] text-muted hover:text-ink" onClick={() => setMore(true)}><ChevronDown size={15} aria-hidden />More…</button>}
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

function Foot({ icon, name, onClick, dot, state }: { icon: LucideIcon; name: string; onClick: () => void; dot: string; state: string }) {
  const { on, label } = useName(state, true);
  return <><span role="img" {...on} className={cx('grid h-6 w-10 cursor-default place-items-center text-[12px]', dot)}>●{label}</span><Item here={false} icon={icon} name={name} onClick={onClick} /></>;
}

type Asked = { id: string; n: number } | null;
function Frame({ place, wanted, go, program, tool }: { place: Place; wanted: Wanted; go: (p: Place) => void; program: Asked; tool: Asked }) {
  const { all } = useHub();
  const [narrow, setNarrow] = useState(() => localStorage.getItem('menu') === 'narrow');
  const running = `${all.running ? `Running on port ${all.port}` : 'Not running'} · ${all.version}`;
  if (!all.welcomed) return <main className="h-full overflow-x-hidden overflow-y-auto"><Safe><Welcome /></Safe></main>;
  return (
    <Narrow value={narrow}>
    <WorkMenu />
    <div className={cx('grid h-full', narrow ? 'grid-cols-[60px_minmax(0,1fr)]' : 'grid-cols-[232px_minmax(0,1fr)]')}>
      <nav aria-label="Main" className={cx('flex min-h-0 flex-col border-r border-line bg-panel', narrow ? 'px-[9px] py-3' : 'p-3')}>
        <div className={cx('flex items-center gap-2 pt-0.5 pb-3 text-[15px] font-bold', narrow ? 'flex-col' : 'pl-2')}><img src={logo} alt="" className="size-6" />{!narrow && <span className="flex-1">Omni AI Hub</span>}
          <button type="button" aria-expanded={!narrow} title={narrow ? 'Open the menu' : 'Fold the menu'} onClick={() => { setNarrow(!narrow); localStorage.setItem('menu', narrow ? 'wide' : 'narrow'); }} className="rounded-lg p-1.5 text-muted hover:bg-raised hover:text-ink">{narrow ? <PanelLeftOpen size={17} aria-hidden /> : <PanelLeftClose size={17} aria-hidden />}<span className="sr-only">{narrow ? 'Open the menu' : 'Fold the menu'}</span></button></div>
        {/* Only the menus scroll: what is below them always stays in sight. */}
        <div className={cx('flex min-h-0 flex-1 flex-col gap-0.5 overflow-x-hidden overflow-y-auto', narrow ? '[scrollbar-width:none]' : 'thin -mr-2 pr-2')}>
        {FIRST.map(([id, name, icon]) => <Item key={id} icon={icon} here={id === place} onClick={() => go(id)} name={name} />)}
        <Abilities place={place} go={go} />
        <Title>Manage</Title>
        {LAST.map(([id, name, icon]) => id === 'tasks' ? <TasksItem key={id} here={id === place} onClick={() => go(id)} /> : id === 'downloads' ? <DownloadsItem key={id} here={id === place} onClick={() => go(id)} /> : <Item key={id} icon={icon} here={id === place} onClick={() => go(id)} name={name} />)}
        </div>
        <div className="pt-3"><Update narrow={narrow} /></div>
        <DoingNow narrow={narrow} />
        {narrow ? <Foot icon={Coffee} name="Buy me a coffee" onClick={() => void api.openLink('https://ko-fi.com/skirov')} dot={all.running ? 'text-good' : 'text-bad'} state={running} />
        : <><div className="px-2 text-[12px] text-muted">
          <span className={all.running ? 'text-good' : 'text-bad'} aria-hidden>● </span>{running}
        </div>
        <button type="button" title="Free and open source. If you like it, you can treat its maker on Ko-fi." onClick={() => void api.openLink('https://ko-fi.com/skirov')}
          className="mt-1 flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-[12px] text-muted hover:text-ink"><Coffee size={14} aria-hidden />Buy me a coffee</button></>}
        {/* The window's ✕ only hides it: this one ends it. */}
        {narrow ? <div className="mt-1"><Item here={false} icon={Power} name="Close Omni AI Hub" onClick={() => void api.quit()} /></div> : <Button className="mt-2 w-full" title={all.stays ? 'Ends the app and its gateway. The ✕ of the window only hides it.' : undefined}
          onClick={() => void api.quit()}>Close Omni AI Hub</Button>}
      </nav>
      <main className={cx('rolls min-h-0 overflow-x-hidden overflow-y-auto', place !== 'play' && place !== 'library' && '[scrollbar-gutter:stable]')}>
        <Safe key={place}>
          {place === 'home' && <Home />}
          {place === 'handbook' && <Handbook />}
          {place === 'library' && <Library />}
          {place === 'providers' && <Providers wanted={wanted?.kind ?? null} chosen={wanted?.preset} />}
          {[...ABILITIES, ...RARE].map((a) => a === place && <Ability key={a} ability={a} />)}
          {place === 'connections' && <Connections key={program?.n} program={program?.id ?? null} />}
          {place === 'tools' && <Tools key={tool?.n} wanted={tool?.id ?? null} />}
          {place === 'tasks' && <Tasks />}
          {place === 'downloads' && <DownloadsScreen />}
          {place === 'usage' && <Usage />}
          {place === 'status' && <StatusScreen />}
          {place === 'settings' && <SettingsScreen />}
        </Safe>
        {/* Stays alive: an answer that is being written goes on while you look elsewhere. */}
        <div hidden={place !== 'play'} className="h-full"><Safe><Playground wanted={wanted} visible={place === 'play'} /></Safe></div>
      </main>
    </div>
    </Narrow>
  );
}

export default function App() {
  const [place, setPlace] = useState<Place>('home');
  const [wanted, setWanted] = useState<Wanted>(null);
  const [program, setProgram] = useState<Asked>(null);
  const [tool, setTool] = useState<Asked>(null);
  const go = useCallback((to: Place, kind?: Service, preset?: string) => {
    setWanted(kind ? { kind, ...(preset && { preset }) } : null);
    setProgram(null);
    setTool(null);
    setPlace(to);
  }, []);
  // A program asked for a page. The Hub keeps it until it is taken: a window that is just opening does not hear the first call.
  useEffect(() => {
    const take = () => void api.going().then((payload) => {
      if (!payload) return;
      // Or where the model for something is chosen.
      const ability = payload.startsWith('ability:') ? payload.slice(8) : '';
      const page = ability === 'compact' ? 'chat' : [...ABILITIES, ...RARE].find((a) => a === ability);
      if (ability) { go(page ?? 'home'); return; }
      if (payload.startsWith('place:')) { go(payload.slice(6) as Place); return; }
      if (payload.startsWith('tool:')) {
        go('tools');
        setTool((before) => ({ id: payload.slice(5), n: (before?.n ?? 0) + 1 }));
        return;
      }
      setProgram((before) => ({ id: payload, n: (before?.n ?? 0) + 1 }));
      setPlace('connections');
    });
    const heard = listen('open', take);
    void heard.then(take);
    return () => void heard.then((stop) => stop());
  }, [go]);
  return <HubProvider go={go}><Frame place={place} wanted={wanted} go={go} program={program} tool={tool} /><Asking /></HubProvider>;
}
