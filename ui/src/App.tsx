import { Component, useState } from 'react';
import type { ReactNode } from 'react';
import * as api from './api.ts';
import logo from '../../src-tauri/icons/128x128.png';
import Connections from './screens/Connections.tsx';
import Home from './screens/Home.tsx';
import Models from './screens/Models.tsx';
import Playground from './screens/Playground.tsx';
import Providers from './screens/Providers.tsx';
import SettingsScreen from './screens/Settings.tsx';
import Usage from './screens/Usage.tsx';
import Welcome from './screens/Welcome.tsx';
import type { Place } from './state.tsx';
import { HubProvider, useHub } from './state.tsx';
import Asking from './Asking.tsx';
import Update from './Update.tsx';
import { Button, cx } from './ui.tsx';

const PLACES: [Place, string][] = [
  ['home', 'Home'], ['providers', 'Providers'], ['models', 'Models'], ['connections', 'Connections'], ['play', 'Playground'], ['usage', 'Usage'],
  ['settings', 'Settings'],
];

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

function Frame({ place, go }: { place: Place; go: (p: Place) => void }) {
  const { all } = useHub();
  if (!all.welcomed) return <main className="h-full overflow-auto"><Safe><Welcome /></Safe></main>;
  return (
    <div className="grid h-full grid-cols-[190px_1fr]">
      <nav aria-label="Main" className="flex flex-col gap-1 border-r border-line bg-panel p-3">
        <div className="flex items-center gap-2 px-2 pt-1 pb-4 text-[16px] font-bold"><img src={logo} alt="" className="size-6" />Omni AI Hub</div>
        {PLACES.map(([id, name]) => (
          <button key={id} type="button" aria-current={id === place ? 'page' : undefined} onClick={() => go(id)}
            className={cx('rounded-lg px-3 py-2 text-left', id === place ? 'bg-accent-soft font-semibold text-accent' : 'hover:bg-raised')}>
            {name}
          </button>
        ))}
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
          {place === 'providers' && <Providers />}
          {place === 'models' && <Models />}
          {place === 'connections' && <Connections />}
          {place === 'usage' && <Usage />}
          {place === 'settings' && <SettingsScreen />}
        </Safe>
        {/* Stays alive: an answer that is being written goes on while you look elsewhere. */}
        <div hidden={place !== 'play'}><Safe><Playground /></Safe></div>
      </main>
    </div>
  );
}

export default function App() {
  const [place, setPlace] = useState<Place>('home');
  return <HubProvider go={setPlace}><Frame place={place} go={setPlace} /><Asking /></HubProvider>;
}
