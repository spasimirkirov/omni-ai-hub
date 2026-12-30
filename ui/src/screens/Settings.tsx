import { useState } from 'react';
import * as api from '../api.ts';
import { pricesFrom } from '../logic.ts';
import Names from './Names.tsx';
import { useHub } from '../state.tsx';
import { Button, Card, Field, Input, Link, Note, Screen, Select, Toggle } from '../ui.tsx';

export default function SettingsScreen() {
  const { all, defaultPort, reload } = useHub();
  const [port, setPort] = useState(String(all.port));
  const [message, setMessage] = useState<{ tone: 'good' | 'bad'; text: string } | null>(null);
  const run = (job: Promise<unknown>, done = '') =>
    job.then(() => setMessage(done ? { tone: 'good', text: done } : null), (e) => setMessage({ tone: 'bad', text: api.errorText(e) })).then(reload);
  const [looking, setLooking] = useState(false);
  const look = async () => {
    setLooking(true);
    const text = await api.lookForUpdate().then(
      (newer) => ({ tone: 'good' as const, text: newer ? 'There is a new version: press Update on the left.' : 'You have the newest version.' }),
      (e) => ({ tone: 'bad' as const, text: api.errorText(e) }));
    setMessage(text);
    setLooking(false);
  };
  return (
    <Screen title="Settings" two>
      {message && <Note tone={message.tone}>{message.text}</Note>}
      <Card title="Gateway">
        <form className="flex items-end gap-2" onSubmit={(e) => { e.preventDefault(); void run(api.setPort(Number(port) || 0), `Now at port ${port}. Change the address in your programs.`); }}>
          <div className="w-40"><Field label="Port">{(id) => <Input id={id} inputMode="numeric" value={port} onChange={(e) => setPort(e.target.value.replace(/\D/g, '').slice(0, 5))} />}</Field></div>
          <Button type="submit" disabled={all.running && Number(port) === all.port}>Change</Button>
          {port !== String(defaultPort) && <Button look="quiet" onClick={() => setPort(String(defaultPort))}>Usual one ({defaultPort})</Button>}
        </form>
        <p className="mt-2 text-[13px] text-muted">Only programs on this computer can reach it.</p>
      </Card>
      <Card title="App">
        <div className="flex flex-col gap-4">
          <div className="flex items-center justify-between gap-4">
            <span>Start with the computer <span className="text-muted">(hidden, in the tray)</span></span>
            <Toggle label="Start with the computer" on={all.autostart} onChange={(on) => void run(api.setAutostart(on))} />
          </div>
          <div className="w-48">
            <Field label="Theme">{(id) => (
              <Select id={id} value={all.theme} onChange={(e) => void run(api.saveSettings({ theme: e.target.value }))}>
                <option value="system">As the system</option><option value="light">Light</option><option value="dark">Dark</option>
              </Select>
            )}</Field>
          </div>
          <div className="flex items-center justify-between gap-4">
            <span className="text-muted">{all.stays ? 'Closing the window leaves the gateway running in the tray.' : 'Another program opened this window: closing it ends the app.'}</span>
            <Button look="danger" onClick={() => void api.quit()}>Close Omni AI Hub</Button>
          </div>
        </div>
      </Card>
      <Card title="New versions">
        <div className="flex items-center justify-between gap-4">
          <span>Look for a new version every day <span className="text-muted">({all.update ? `${all.update.version} is ready` : `you have ${all.version}`})</span></span>
          <span className="flex items-center gap-3">
            <Button busy={looking} onClick={() => void look()}>Look now</Button>
            <Toggle label="Look for a new version every day" on={all.look_for_updates} onChange={(on) => void run(api.saveSettings({ lookForUpdates: on }))} />
          </span>
        </div>
        <p className="mt-2 text-[13px] text-muted">GitHub is asked for the newest version. Nothing about you is sent, and nothing is installed until you say so.</p>
      </Card>
      <Card title="Prices">
        <div className="flex items-center justify-between gap-4">
          <span>Look for new prices every day <span className="text-muted">({pricesFrom(all.prices_checked)})</span></span>
          <span className="flex items-center gap-3">
            <Button onClick={() => void run(api.updatePrices(), 'The prices are up to date.')}>Update now</Button>
            <Toggle label="Look for new prices every day" on={all.update_prices} onChange={(on) => void run(api.saveSettings({ updatePrices: on }))} />
          </span>
        </div>
        <p className="mt-2 text-[13px] text-muted">The public list of models.dev is downloaded. Nothing about you or your models is sent.</p>
      </Card>
      <Names />
      <Card title="Your data">
        <p className="text-muted">Keys are in the key store of your system. What your programs send and get is never saved. The chats of the Playground, and the pictures and videos you make there, stay on this computer. The rest of the setup is in</p>
        <code className="mt-1 block font-mono text-[13px] break-all select-text">{all.config_path}</code>
      </Card>
      <p className="self-end text-[13px] text-muted">
        Omni AI Hub is free and open source. <Link url="https://github.com/spasimirkirov/omni-ai-hub">GitHub</Link> · <Link url="https://ko-fi.com/skirov">Support on Ko-fi</Link>
      </p>
    </Screen>
  );
}
