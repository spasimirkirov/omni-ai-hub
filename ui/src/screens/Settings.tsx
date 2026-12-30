import { Database, Network, Palette, RefreshCw, Tag } from 'lucide-react';
import { useState } from 'react';
import * as api from '../api.ts';
import { pricesFrom } from '../logic.ts';
import Names from './Names.tsx';
import { Row, Rows, Sections } from '../Sections.tsx';
import { useHub } from '../state.tsx';
import { Button, Copy, Input, Link, Note, Screen, Select, Toggle } from '../ui.tsx';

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
    <Screen title="Settings">
      {/* Seen wherever one has scrolled to. */}
      {message && <div className="fixed right-8 bottom-8 z-20 max-w-md shadow-2xl"><Note tone={message.tone} side={<Button look="quiet" className="!px-1.5 !py-0" aria-label="Close this message" onClick={() => setMessage(null)}>✕</Button>}>{message.text}</Note></div>}
      <Sections label="Jump to" parts={[
        {
          id: 'app', title: 'General', icon: Palette, about: 'How the app looks and when it runs.', body: (
            <Rows>
              <Row title="Theme" labelFor="theme">
                <Select id="theme" className="!w-48" value={all.theme} onChange={(e) => void run(api.saveSettings({ theme: e.target.value }))}>
                  <option value="system">As the system</option><option value="light">Light</option><option value="dark">Dark</option>
                </Select>
              </Row>
              <Row title="Start with the computer" about="It starts hidden, in the tray."><Toggle label="Start with the computer" on={all.autostart} onChange={(on) => void run(api.setAutostart(on))} /></Row>
              <Row title="When you close the window" about={all.stays ? 'Your programs keep their models: the Hub goes on in the tray. The button at the bottom left ends it.' : 'Another program opened this window: closing it ends the Hub.'} />
            </Rows>
          ),
        },
        {
          id: 'gateway', title: 'Gateway', icon: Network, about: 'Where your programs find the Hub. Only programs on this computer can reach it.', body: (
            <Rows>
              <Row title="Port" labelFor="port" about="After a change, your programs need the new address.">
                <form className="flex items-center gap-2" onSubmit={(e) => { e.preventDefault(); void run(api.setPort(Number(port) || 0), `Now at port ${port}. Change the address in your programs.`); }}>
                  {port !== String(defaultPort) && <Button look="quiet" onClick={() => setPort(String(defaultPort))}>Usual one ({defaultPort})</Button>}
                  <Input id="port" className="!w-28 text-center tabular-nums" inputMode="numeric" value={port} onChange={(e) => setPort(e.target.value.replace(/\D/g, '').slice(0, 5))} />
                  <Button type="submit" disabled={all.running && Number(port) === all.port}>Change</Button>
                </form>
              </Row>
              <Row title="Address"><code className="font-mono text-[13px] text-muted select-text">http://127.0.0.1:{all.port}/v1</code><Copy text={`http://127.0.0.1:${all.port}/v1`} /></Row>
            </Rows>
          ),
        },
        {
          id: 'updates', title: 'Updates', icon: RefreshCw, about: 'Nothing about you or your models is sent.', body: (
            <Rows>
              <Row title="Look for a new version every day" about={`${all.update ? `${all.update.version} is ready` : `You have ${all.version}`}. GitHub is asked. Nothing is installed until you say so.`}>
                <Button busy={looking} onClick={() => void look()}>Look now</Button>
                <Toggle label="Look for a new version every day" on={all.look_for_updates} onChange={(on) => void run(api.saveSettings({ lookForUpdates: on }))} />
              </Row>
              <Row title="Look for new prices every day" about={<>The public list of models.dev, <span>{pricesFrom(all.prices_checked)}</span>.</>}>
                <Button onClick={() => void run(api.updatePrices(), 'The prices are up to date.')}>Update now</Button>
                <Toggle label="Look for new prices every day" on={all.update_prices} onChange={(on) => void run(api.saveSettings({ updatePrices: on }))} />
              </Row>
            </Rows>
          ),
        },
        { id: 'names', title: 'Your own names', icon: Tag, about: 'For a program that insists on a name of its own, such as gpt-4o: choose which model answers to it. Several can stand behind one name.', body: <Names /> },
        {
          id: 'data', title: 'Your data', icon: Database, about: 'What is kept, and where.', body: (
            <Rows>
              <Row title="Keys" about="In the key store of your system." />
              <Row title="What your programs send and get" about="Never saved." />
              <Row title="Chats, pictures and videos of the Playground" about="They stay on this computer." />
              <Row title="The rest of the setup" about={<code className="font-mono break-all select-text">{all.config_path}</code>}><Copy text={all.config_path} label="Copy the path" /></Row>
              <Row title="Free and open source" about={`Omni AI Hub ${all.version}, MIT licence.`}><Link url="https://github.com/spasimirkirov/omni-ai-hub">GitHub</Link><Link url="https://ko-fi.com/skirov">Support on Ko-fi</Link></Row>
            </Rows>
          ),
        },
      ]} />
    </Screen>
  );
}
