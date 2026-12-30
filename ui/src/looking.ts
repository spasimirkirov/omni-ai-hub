// What the app finds while it looks: one line for each step, shown until everything is there.
import { listen } from '@tauri-apps/api/event';
import { useEffect, useState } from 'react';

/** `begin` starts the look, once the steps can be heard; it is run again when `of` changes. */
export function useLooking(begin: () => void, of: unknown): Record<string, string> {
  const [found, setFound] = useState<Record<string, string>>({});
  useEffect(() => {
    let current = true;
    setFound({});
    const heard = listen<[string, string]>('looking', ({ payload: [step, text] }) => setFound((have) => ({ ...have, [step]: text })));
    void heard.then(() => { if (current) begin(); });
    return () => { current = false; void heard.then((stop) => stop()); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [of]);
  return found;
}
