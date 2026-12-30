// Basalt on this computer: where it answers, and what is still to be done for it.
import { useEffect, useRef, useState } from 'react';
import * as api from './api.ts';
import type { BasaltHere as Here } from './types.ts';
import { Button, Link, Note } from './ui.tsx';

export const BASALT_KEY = 'Basalt Desktop shows its key while “Share the API on my network” is on. ';

const same = (a: string, b: string) => a.replace('//localhost', '//127.0.0.1').replace(/\/$/, '') === b;
const onThisComputer = (url: string) => /^https?:\/\/(localhost|127\.)/.test(url);

/** A new connection gets the right address by itself. One that was added is only told. */
export function BasaltHere({ address, added, onAddress }: { address: string; added: boolean; onAddress: (url: string) => void }) {
  const [here, setHere] = useState<Here | null>(null);
  const now = useRef({ address, onAddress, given: address });
  now.current = { ...now.current, address, onAddress };
  useEffect(() => {
    const look = () => void api.basaltHere().then((found) => {
      setHere(found);
      const { address, given, onAddress } = now.current;
      // What the user typed stays.
      if (!added && address === given) { now.current.given = found.base_url; onAddress(found.base_url); }
    }, () => {});
    look();
    // It may have been started meanwhile.
    window.addEventListener('focus', look);
    return () => window.removeEventListener('focus', look);
  }, [added]);
  if (address && !onThisComputer(address)) return null;
  const moved = added && here?.running && address && !same(address, here.base_url);
  return (
    <div className="mb-4 min-h-[46px]">
      {here && (moved ? <Note tone="warn" side={<Button onClick={() => onAddress(here.base_url)}>Use this address</Button>}>Basalt answers at {here.base_url} now. Press Save after that.</Note>
        : here.running ? <Note tone="good">Basalt is running on this computer.</Note>
          : here.desktop ? <Note tone="warn">Basalt Desktop is installed, but its engine is not running. Download a model in it and press Start.</Note>
            : <Note side={<Link url="https://github.com/jesdga95/basalt-desktop/releases">Get Basalt Desktop</Link>}>Basalt was not found on this computer.</Note>)}
    </div>
  );
}
