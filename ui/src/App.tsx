import { Component, useCallback, useState } from 'react';
import type { ReactNode } from 'react';
import * as api from './api.ts';
import logo from '../../src-tauri/icons/128x128.png';
import Connections from './screens/Connections.tsx';
import Home from './screens/Home.tsx';
import Ability from './screens/Ability.tsx';
import Computer from './screens/Computer.tsx';
import type { Wanted } from './screens/Playground.tsx';
import Playground from './screens/Playground.tsx';
import Providers from './screens/Providers.tsx';
import SettingsScreen from './screens/Settings.tsx';
import Tools from './screens/Tools.tsx';
import Usage from './screens/Usage.tsx';
import Welcome from './screens/Welcome.tsx';
import { ABILITIES, can, choices, inUse, RARE, SERVICE_LABELS } from './logic.ts';
import type { Place } from './state.tsx';
import { HubProvider, useHub } from './state.tsx';
import Asking from './Asking.tsx';
import Update from './Update.tsx';
import type { Service } from './types.ts';
import { Button, cx } from './ui.tsx';

const FIRST: [Place, string][] = [['home', 'Home'], ['providers', 'Providers']];
const LAST: [Place, string][] = [['connections', 'Connections'], ['tools', 'Tools'], ['play', 'Playground'], ['usage', 'Usage'], ['settings', 'Settings']];

function Item({ here, onClick, name, about }: { here: boolean; onClick: () => void; name: string; about?: string }) {
  return (
    <button type="button" aria-current={here ? 'page' : undefined} onClick={onClick}
      className={cx('rounded-lg px-3 text-left', about === undefined ? 'py-1.5' : 'py-1', here ? 'bg-accent-soft text-accent' : 'hover:bg-raised')}>
      <span className={cx('block', here && 'font-semibold')}>{name}</span>
      {about !== undefined && <span className="block truncate text-[12px] text-muted" title={about}>{about || 'Nothing chosen'}</span>}
    </button>
  );
}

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
    return <Item key={a} here={a === place} onClick={() => go(a)} name={SERVICE_LABELS[a]} about={id.slice(id.indexOf('/') + 1)} />;
  };
  return (
    <div className="my-1 flex flex-col gap-0.5 border-y border-line py-2">
      {ABILITIES.map(item)}
      {rare ? RARE.map(item) : <button type="button" className="px-3 py-1 text-left text-[13px] text-muted hover:text-ink" onClick={() => setMore(true)}>More…</button>}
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

function Frame({ place, wanted, go }: { place: Place; wanted: Wanted; go: (p: Place) => void }) {
  const { all } = useHub();
  if (!all.welcomed) return <main className="h-full overflow-auto"><Safe><Welcome /></Safe></main>;
  return (
    <div className="grid h-full grid-cols-[190px_1fr]">
      <nav aria-label="Main" className="flex min-h-0 flex-col gap-0.5 overflow-auto border-r border-line bg-panel p-3">
        <div className="flex items-center gap-2 px-2 pt-1 pb-3 text-[16px] font-bold"><img src={logo} alt="" className="size-6" />Omni AI Hub</div>
        {FIRST.map(([id, name]) => <Item key={id} here={id === (place === 'computer' ? 'providers' : place)} onClick={() => go(id)} name={name} />)}
        <Abilities place={place} go={go} />
        {LAST.map(([id, name]) => <Item key={id} here={id === place} onClick={() => go(id)} name={name} />)}
        <div className="mt-auto"><Update /></div>
        <div className="px-2 text-[13px] text-muted">
          <span className={all.running ? 'text-good' : 'text-bad'} aria-hidden>● </span>
          {all.running ? `Running on port ${all.port}` : 'Not running'}
          <div>Version {all.version}</div>
        </div>
        {/* The window's ✕ only hides it: this one ends it. */}
        <Button className="mt-2 w-full" title={all.stays ? 'Ends the app and its gateway. The ✕ of the window only hides it.' : undefined}
          onClick={() => void api.quit()}>Close Omni AI Hub</Button>
      </nav>
      <main className="min-h-0 overflow-auto">
        <Safe key={place}>
          {place === 'home' && <Home />}
          {place === 'computer' && <Computer />}
          {place === 'providers' && <Providers />}
          {[...ABILITIES, ...RARE].map((a) => a === place && <Ability key={a} ability={a} />)}
          {place === 'connections' && <Connections />}
          {place === 'tools' && <Tools />}
          {place === 'usage' && <Usage />}
          {place === 'settings' && <SettingsScreen />}
        </Safe>
        {/* Stays alive: an answer that is being written goes on while you look elsewhere. */}
        <div hidden={place !== 'play'}><Safe><Playground wanted={wanted} visible={place === 'play'} /></Safe></div>
      </main>
    </div>
  );
}

export default function App() {
  const [place, setPlace] = useState<Place>('home');
  const [wanted, setWanted] = useState<Wanted>(null);
  const go = useCallback((to: Place, kind?: Service) => {
    if (kind) setWanted({ kind });
    setPlace(to);
  }, []);
  return <HubProvider go={go}><Frame place={place} wanted={wanted} go={go} /><Asking /></HubProvider>;
}
