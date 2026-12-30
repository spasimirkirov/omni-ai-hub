// What is set up, as the app says it: loaded once, and again after every change.
import { listen } from '@tauri-apps/api/event';
import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import type { ReactNode } from 'react';
import * as api from './api.ts';
import type { Everything, Preset, Service } from './types.ts';

/** The ability menus are named by their ability. */
export type Place = 'home' | 'providers' | 'connections' | 'tools' | 'play' | 'usage' | 'settings' | Service;
interface Hub {
  all: Everything;
  presets: Preset[];
  defaultPort: number;
  /** Without /v1 */
  base: string;
  reload: () => Promise<void>;
  /** `kind`: what the Playground opens on; `preset`: the provider that is to be added. */
  go: (place: Place, kind?: Service, preset?: string) => void;
}
const Context = createContext<Hub | null>(null);

export function useHub(): Hub {
  const hub = useContext(Context);
  if (!hub) throw new Error('outside of the hub');
  return hub;
}

export function HubProvider({ go, children }: { go: Hub['go']; children: ReactNode }) {
  const [all, setAll] = useState<Everything | null>(null);
  const [catalog, setCatalog] = useState<{ presets: Preset[]; default_port: number } | null>(null);
  const [error, setError] = useState('');
  const reload = useCallback(async () => {
    try {
      setAll(await api.load());
    } catch (e) {
      setError(api.errorText(e));
    }
  }, []);
  useEffect(() => {
    void reload();
    api.catalog().then(setCatalog, (e) => setError(api.errorText(e)));
    // Another window or program may have changed something.
    const again = () => void reload();
    window.addEventListener('focus', again);
    const heard = [listen('asking', again), listen('update', again)];
    return () => { window.removeEventListener('focus', again); heard.forEach((h) => void h.then((stop) => stop())); };
  }, [reload]);
  useEffect(() => {
    const dark = window.matchMedia('(prefers-color-scheme: dark)');
    const apply = () => {
      const theme = all?.theme ?? 'system';
      document.documentElement.dataset.theme = theme === 'system' ? (dark.matches ? 'dark' : 'light') : theme;
    };
    apply();
    dark.addEventListener('change', apply);
    return () => dark.removeEventListener('change', apply);
  }, [all?.theme]);
  const value = useMemo(
    () => all && catalog && { all, presets: catalog.presets, defaultPort: catalog.default_port, base: `http://127.0.0.1:${all.port}`, reload, go },
    [all, catalog, reload, go]);
  if (!value) return <p className="p-6 text-muted" role="status">{error || 'Starting…'}</p>;
  return <Context.Provider value={value}>{children}</Context.Provider>;
}
