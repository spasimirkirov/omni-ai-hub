import assert from 'node:assert/strict';
import test from 'node:test';
import { about, begun, seconds, steady, troublesHere, abilityLines, allowedServices, downloaded, inUse, moment, wav, choices, dollarsToMicro, everyDay, modelFor, modelLines, money, perMillion, presetForKey, pricesFrom, sumMoney, toggleService, trialModel } from './logic.ts';
import { asCurl, snippets } from './snippets.ts';
import type { Alias, OfferedModel, Preset, Provider, ReadyModel, Service, Uses } from './types.ts';

const offered = (id: string, extra: Partial<OfferedModel> = {}): OfferedModel =>
  ({ id, free: false, services: ['chat'], price: null, recommended: false, released: '', ...extra });

test('times are read as people say them', () => {
  assert.deepEqual([null, 850, 12_340, 59_990, 1_020_000, 3_900_000].map(seconds), ['–', '850 ms', '12.3 s', '1 min 0 s', '17 min 0 s', '1 h 5 min']);
  assert.deepEqual([900, 38_000, 125_000, 5_400_000].map(about), ['a few seconds', 'about 40 s', 'about 2 min', 'about 1.5 h']);
});

test('a session is named by its start', () => assert.equal(moment(new Date(2026, 0, 2, 3, 4, 5)), '2026-01-02_03-04-05'));
test('a chat and a session begun in one second do not share their files', () => {
  const now = new Date(2030, 0, 2, 3, 4, 5, 600).getTime();
  assert.deepEqual([begun(now), begun(now), begun(now + 5000)], ['2030-01-02_03-04-05', '2030-01-02_03-04-06', '2030-01-02_03-04-10']);
});

test('seeing and thinking come and go with chat', () => {
  assert.deepEqual(toggleService([], 'vision'), ['chat', 'vision']);
  assert.deepEqual(toggleService(['chat', 'vision', 'reasoning'], 'chat'), []);
  assert.deepEqual(toggleService(['chat', 'vision'], 'vision'), ['chat']);
  assert.deepEqual(allowedServices(['chat', 'tts']), ['chat', 'vision', 'reasoning', 'tts']);
  assert.deepEqual(allowedServices(['tts']), ['tts']);
});

test('what is saved stays in the table, also when the provider no longer lists it', () => {
  const lines = modelLines([{ id: 'gone', services: ['tts'] }, { id: 'b', services: ['chat', 'vision'] }], [offered('a', { free: true }), offered('b')], ['chat']);
  assert.deepEqual(lines.map((l) => [l.id, l.on, l.listed]), [['a', false, true], ['b', true, true], ['gone', true, false]]);
  assert.deepEqual(lines[1]?.services, ['chat', 'vision']);
  assert.equal(modelLines([], null, ['chat']).length, 0);
});

test('a key suggests its provider only by an unmistakable beginning', () => {
  const presets = [['openai', 'sk-proj-'], ['anthropic', 'sk-ant-'], ['deepseek', '']].map(([id, key_prefix]) => ({ id, key_prefix }) as Preset);
  assert.equal(presetForKey('  sk-ant-abc', presets)?.id, 'anthropic');
  assert.equal(presetForKey('sk-abc', presets), null);
  assert.equal(presetForKey('', presets), null);
});

test('says when the prices were checked', () => {
  const now = new Date(2026, 11, 28, 9).getTime();
  assert.equal(pricesFrom(null, now), 'built into this version');
  assert.equal(pricesFrom(new Date(2026, 11, 28, 1).getTime(), now), 'checked today');
  assert.equal(pricesFrom(new Date(2026, 11, 27, 23).getTime(), now), 'checked yesterday');
  assert.equal(pricesFrom(new Date(2026, 11, 20, 9).getTime(), now), 'checked 8 days ago');
});

test('an unknown price is never $0', () => {
  assert.equal(money(null), 'unknown');
  assert.equal(money(0), '$0');
  assert.equal(sumMoney({ cost_nano: 0, unknown: 2 }), 'unknown');
  assert.equal(sumMoney({ cost_nano: 0, unknown: 0 }), '$0');
  assert.equal(money(1), '<$0.0001');
  assert.equal(money(1_200_000), '$0.0012');
  assert.equal(money(1_234_560_000_000), '$1,234.56');
  assert.equal(perMillion(150_000), '$0.15');
  assert.equal(dollarsToMicro('2,5'), 2_500_000);
  assert.equal(dollarsToMicro(' '), undefined);
  assert.equal(dollarsToMicro('-1'), undefined);
});

test('every day has a bar, also over a month end', () => {
  const days = everyDay([{ name: '2026-03-01', n: 5 }], 3, (name) => ({ name, n: 0 }), new Date(2026, 2, 2));
  assert.deepEqual(days, [{ name: '2026-02-28', n: 0 }, { name: '2026-03-01', n: 5 }, { name: '2026-03-02', n: 0 }]);
});

test('a name offers what its models can do', () => {
  const providers = [{ id: 'p', name: 'P', models: [{ id: 'a', services: ['chat'] }, { id: 'b', services: ['images'] }] }] as unknown as Provider[];
  const aliases: Alias[] = [{ name: 'fast', spread: false, targets: [{ model: 'p/a', weight: 1 }, { model: 'gone/x', weight: 1 }] }];
  assert.deepEqual(choices(providers, aliases, 'chat').map((c) => c.id), ['fast', 'p/a']);
  assert.deepEqual(choices(providers, aliases, 'images').map((c) => c.id), ['p/b']);
});

test('Claude Code and Codex get a model that speaks their format', () => {
  const model = [{ id: 'm', services: ['chat'] }];
  const providers = [['o', 'openai'], ['c', 'anthropic'], ['l', 'ollama-local']].map(([id, preset]) => ({ id, preset, name: id, models: model })) as unknown as Provider[];
  const presets = [['openai', 'cloud', ['responses']], ['anthropic', 'cloud', ['messages']], ['ollama-local', 'local', []]]
    .map(([id, category, agents]) => ({ id, category, agents })) as unknown as Preset[];
  const alias: Alias[] = [{ name: 'fast', spread: false, targets: [{ model: 'o/m', weight: 1 }] }];
  assert.equal(modelFor(undefined, providers, alias, presets), 'fast');
  assert.equal(modelFor('messages', providers, alias, presets), 'c/m');
  assert.equal(modelFor('responses', providers, alias, presets), 'o/m');
  assert.equal(modelFor('messages', providers, alias, presets, ['o/m', 'l/m']), 'l/m');
  assert.equal(modelFor('messages', providers.slice(0, 1), alias, presets), null);
});

test('the first question goes to a free model when there is one', () => {
  const provider = (...ids: string[]) => ({ models: ids.map((id) => ({ id, services: id === 'pic:free' ? ['images'] : ['chat'] })) }) as unknown as Provider;
  assert.equal(trialModel(provider('anthropic/a', 'openrouter/free'))?.id, 'openrouter/free');
  assert.equal(trialModel(provider('a', 'pic:free', 'b:free'))?.id, 'b:free');
  assert.equal(trialModel(provider('a', 'b'))?.id, 'a');
  assert.equal(trialModel(provider('pic:free')), undefined);
});

test('a download shows how far it is, also when its size is not known', () => {
  assert.deepEqual(downloaded(0, 0), { part: 0, text: 'Starting…' });
  assert.deepEqual(downloaded(5_000_000, 10_000_000), { part: 0.5, text: '5.0 of 10.0 MB' });
  assert.deepEqual(downloaded(2_500_000, 0), { part: null, text: '2.5 MB' });
  assert.deepEqual(downloaded(12, 10), { part: 1, text: 'Installing…' });
});

test('every snippet has the address, and a quote cannot leave the command', () => {
  for (const s of snippets('http://127.0.0.1:16664', 'KEY', 'fast')) {
    assert.ok(s.code.includes('http://127.0.0.1:16664') && s.code.includes('fast'), s.id);
  }
  assert.ok(asCurl('http://x', '/chat', { a: "it's" }).includes("it'\\''s"));
});

test('an ability shows the one in use first, then what is on, then the rest', () => {
  const p = (id: string, local: boolean, models: [string, Service[]][]) =>
    ({ id, name: id, local, models: models.map(([m, services]) => ({ id: m, services })) }) as unknown as Provider;
  const providers = [p('far', false, [['a', ['chat']], ['b', ['chat', 'vision']]]), p('near', true, [['c', ['chat']], ['say', ['tts']]])];
  const offers = [{ provider: 'far', problem: null, models: ['a', 'new'].map((id) => offered(id, { services: ['chat', 'vision'] })) }];
  const ids = (ability: Service) => abilityLines(providers, offers, ability).map((l) => l.id + (l.on ? '' : ' off'));
  assert.deepEqual(ids('chat'), ['near/c', 'far/a', 'far/b', 'far/new off']);
  assert.deepEqual(ids('vision'), ['far/a off', 'far/b', 'far/new off']);
  assert.deepEqual(ids('decision'), ['near/c', 'far/a', 'far/b'], 'a chat model decides too');
  const judge = [{ provider: 'near', problem: null, models: [offered('tev1', { services: ['decision'] })] }];
  assert.equal(abilityLines(providers, judge, 'decision')[0]?.id, 'near/tev1', 'one made for it comes before the chat models');
  assert.deepEqual([inUse({ chat: ['x'] }, 'vision'), inUse({ chat: ['x'], vision: ['y'] }, 'vision'), inUse({ chat: ['x'] }, 'tts')], [['x'], ['y'], []]);
});

test('a list does not jump when something in it is switched', () => {
  const line = (id: string, on: boolean) => ({ id, on });
  const before = [line('a', true), line('b', false), line('c', true)];
  assert.deepEqual(steady([line('b', true), line('a', true), line('new', true)], before), [line('a', true), line('b', true), line('c', false), line('new', true)]);
});

test('a recording becomes a wav file', () => {
  const file = wav(new Float32Array([0, 1, -2]), 16000);
  assert.equal(file.length, 50);
  assert.equal(String.fromCharCode(...file.slice(0, 4), ...file.slice(8, 12)), 'RIFFWAVE');
  assert.deepEqual([...new Int16Array(file.buffer, 44)], [0, 32767, -32767]);
});

test('a provider that is silent is told only where it matters', () => {
  const provider = (id: string, preset: string, models: number) => ({ id, name: id, preset, models: Array(models).fill({ id: 'm', services: [] }) }) as unknown as Provider;
  const presets = [{ id: 'comfyui', services: ['images', 'video'] }, { id: 'groq', services: ['chat', 'stt'] }] as unknown as Preset[];
  const offers = (id: string) => [{ provider: id, models: [], problem: 'does not answer' }];
  const seen = (p: Provider, ability: Service) => troublesHere([p], presets, offers(p.id), ability).length;
  assert.equal(seen(provider('c', 'comfyui', 0), 'chat'), 0);
  assert.equal(seen(provider('c', 'comfyui', 0), 'images'), 1);
  assert.equal(seen(provider('c', 'comfyui', 3), 'images'), 0);
  assert.equal(seen(provider('g', 'groq', 1), 'stt'), 1);
  assert.equal(seen(provider('g', 'groq', 1), 'tts'), 0);
});
