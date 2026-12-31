import assert from 'node:assert/strict';
import test from 'node:test';
import { nameOf, sourcesAt, toMessages, turn } from './agent.ts';
import type { Answer, Item, Reply, Tool, Turn } from './agent.ts';
import type { Chunk } from './chat.ts';
import type { Message } from './context.ts';

const tool = (name: string): Tool => ({ type: 'function', function: { name, description: '', parameters: {} } });
const wants = (name: string, args: string): Chunk => ({ text: '', thinking: '', calls: [{ index: 0, id: 'c1', function: { name, arguments: args } }] });
const says = (text: string): Chunk => ({ text, thinking: '', calls: [] });
const good: Reply = { status: 200, raw: '' };

function setup(answers: (Chunk | Reply)[], more: Partial<Turn> = {}) {
  const asked: { messages: Message[]; tools: Tool[] }[] = [];
  const o: Turn = {
    items: [{ role: 'user', text: 'Draw a fox' }], system: 'Be kind.', tools: () => [tool('draw')], sees: true, sizes: { limit: 8000, reserve: 1000 }, summary: { count: 0, text: '' },
    ask: async (messages, tools, onChunk) => { asked.push({ messages, tools }); const a = answers.shift()!; if ('status' in a) return a; onChunk(a); return good; },
    sumUp: async () => 'the short story', use: async (call, input) => ({ text: `${call.name} ${JSON.stringify(input)}`, made: ['a.png'] }), onChange: () => {}, stopped: () => false, ...more,
  };
  return { o, asked };
}

test('a tool is used and its result goes back to the model', async () => {
  const { o, asked } = setup([wants('draw', '{"what":"fox"}'), says('Here it is.')]);
  const items = await turn(o);
  assert.deepEqual(items.map((i) => i.role), ['user', 'assistant', 'assistant']);
  assert.deepEqual((items[1] as Answer).calls?.[0]?.result, { text: 'draw {"what":"fox"}', made: ['a.png'] });
  assert.deepEqual(asked[1]!.messages.map((m) => m.role), ['system', 'user', 'assistant', 'tool']);
  assert.equal((items[2] as Answer).text, 'Here it is.');
});

test('a wrong name, a broken input and a failing tool are told to the model, not to the user as a crash', async () => {
  const results: string[] = [];
  for (const [chunk, use] of [[wants('dance', '{}')], [wants('draw', '{"wh')], [wants('draw', '{}'), async () => { throw new Error('no paper'); }]] as [Chunk, Turn['use']?][]) {
    const { o } = setup([chunk, says('Sorry.')], use ? { use } : {});
    results.push((((await turn(o))[1] as Answer).calls![0]!.result!).text);
  }
  assert.match(results[0]!, /no tool "dance"/);
  assert.match(results[1]!, /not a valid JSON/);
  assert.equal(results[2], 'no paper');
});

test('the very same call that failed is not done again, and the model has to answer in words', async () => {
  let used = 0;
  const { o, asked } = setup([wants('draw', '{}'), wants('draw', '{}'), says('It does not work.')], { use: async () => { used++; throw new Error('no paper'); } });
  const items = await turn(o);
  assert.deepEqual([used, asked.at(-1)!.tools.length, (items.at(-1) as Answer).text], [1, 0, 'It does not work.']);
  // Something that worked in between may have helped.
  used = 0;
  const again = setup([wants('draw', '{}'), wants('draw', '{"get":1}'), wants('draw', '{}'), says('Done')], { use: async (_, input) => { used++; if (used === 1) throw new Error('no paper'); return { text: JSON.stringify(input) }; } });
  await turn(again.o);
  assert.equal(used, 3);
});

test('a model that cannot use tools is asked again without them', async () => {
  const { o, asked } = setup([{ status: 400, raw: 'This model does not support tools' }, says('Hello')]);
  const items = await turn(o);
  assert.deepEqual([asked[0]!.tools.length, asked[1]!.tools.length, items.length], [1, 0, 2]);
});

test('a refusal is shown, and a talk that is too long for the model is made shorter', async () => {
  const { o } = setup([{ status: 402, raw: 'No credits left' }]);
  assert.equal(((await turn(o)).at(-1) as Answer).error, 'No credits left');
  const long: Item[] = Array.from({ length: 20 }, (_, i) => (i % 2 ? { role: 'assistant', text: 'word '.repeat(200) } : { role: 'user', text: 'word '.repeat(200) }));
  let kept = { count: 0, text: '' };
  const second = setup([{ status: 400, raw: '{"n_ctx": 3000}' }, says('Yes')], { items: [...long, { role: 'user', text: 'And?' }], sizes: { limit: 100_000, reserve: 500 }, onChange: (_, s) => { kept = s; } });
  const items = await turn(second.o);
  assert.equal((items.at(-1) as Answer).text, 'Yes');
  assert.ok(second.asked[1]!.messages.length < 12 && kept.count > 0 && kept.text === 'the short story');
  assert.match(second.asked[1]!.messages[0]!.content as string, /the short story/);
});

test('what does not fit is told by the Hub, but not when the size is only a guess', async () => {
  const items: Item[] = [{ role: 'user', text: 'word '.repeat(20_000) }];
  const told = setup([says('Yes')], { items });
  assert.match(((await turn(told.o)).at(-1) as Answer).error!, /^The Hub did not send this/);
  assert.equal(told.asked.length, 0);
  const guessed = setup([says('Yes')], { items, sizes: { limit: 8000, reserve: 1000, known: false } });
  assert.equal(((await turn(guessed.o)).at(-1) as Answer).text, 'Yes');
});

test('it ends when it is stopped or goes round and round', async () => {
  let stop = false;
  const first = setup([wants('draw', '{}'), says('no')], { use: async () => { stop = true; return { text: 'x' }; }, stopped: () => stop });
  assert.equal((await turn(first.o)).length, 2);
  assert.equal(first.asked.length, 1);
  const second = setup(Array.from({ length: 50 }, () => wants('draw', '{}')));
  assert.match(((await turn(second.o)).at(-1) as Answer).error!, /too many times/);
  assert.ok(second.asked.length <= 15);
});

test('a model that only thinks is told to go on, and says so when that does not help', async () => {
  const thinks: Chunk = { text: '', thinking: 'I will draw it.', calls: [] };
  const calm: boolean[] = [];
  const { o, asked } = setup([wants('look', '{}'), thinks, wants('draw', '{}'), says('Done.')], { tools: () => [tool('look'), tool('draw')], use: async () => ({ text: 'ok' }) });
  const ask = o.ask;
  o.ask = (m, t, c, noThinking) => { calm.push(noThinking); return ask(m, t, c, noThinking); };
  const items = await turn(o);
  assert.deepEqual(items.map((i) => (i as Answer).calls?.[0]?.name ?? i.text), ['Draw a fox', 'look', 'draw', 'Done.']);
  assert.match(asked[2]!.messages.at(-1)!.content as string, /was empty/);
  assert.deepEqual(calm, [false, false, true, false]);
  assert.ok(!JSON.stringify(asked[3]!.messages).includes('was empty'));

  const never = setup([thinks, thinks, thinks, says('too late')]);
  const end = await turn(never.o);
  assert.deepEqual([end.length, never.asked.length], [2, 3]);
  assert.match((end[1] as Answer).error!, /bigger model/);
  // After a picture no words are needed.
  const quiet = setup([wants('draw', '{}'), thinks, says('no')]);
  assert.deepEqual([(await turn(quiet.o)).length, quiet.asked.length], [3, 2]);
});

test('a call without a result still has an answer', () => {
  const messages = toMessages([{ role: 'user', text: 'a', images: ['data:x'] }, { role: 'assistant', text: '', calls: [{ id: '1', name: 'draw', args: '' }] }, { role: 'assistant', text: '', error: 'x' }]);
  assert.deepEqual(messages.map((m) => m.role), ['user', 'assistant', 'tool']);
  assert.equal(messages[1]!.tool_calls![0]!.function.arguments, '{}');
});

test('pictures of a tool are shown to a model that sees, and the count of messages stays the same', () => {
  const items = (look?: string[]): Item[] => [{ role: 'user', text: 'a' }, { role: 'assistant', text: '', calls: [{ id: '1', name: 'draw', args: '', result: { text: 'ok', shown: 1, look } }] }];
  assert.deepEqual(toMessages(items(['data:x'])).at(-1)!.content, [{ type: 'text', text: '[Pictures from the tools]' }, { type: 'image_url', image_url: { url: 'data:x' } }]);
  assert.match(toMessages(items(['data:x']), false).at(-1)!.content as string, /you do not/);
  assert.equal(toMessages(items()).length, 4);
});

test('a chat is named by its first sentence', () => {
  assert.equal(nameOf('  Нарисувай ми лисица. После я направи синя.'), 'Нарисувай ми лисица');
  assert.equal(nameOf('What is version 2.5 of it? Tell me'), 'What is version 2.5 of it?');
  assert.ok(nameOf('word '.repeat(40)).length <= 60);
  assert.equal(nameOf('\n'), 'New chat');
});

test('a model that says the same over and over is ended, and the rest is cut away', async () => {
  const again = 'The sky is a clear blue. The grass is green. ';
  let ended = 0;
  const { o } = setup([says(`A nice hill. ${again.repeat(20)}`)], { enough: () => { ended++; } });
  const said = ((await turn(o)).at(-1) as Answer).text;
  assert.equal(ended, 1);
  assert.ok(said.startsWith('A nice hill. The sky') && said.endsWith(' …') && said.length < 700, String(said.length));
});

test('the sources stand under the last words of a turn, each once', () => {
  const s = (url: string) => ({ title: url, url, from: 'BBC News', published: '' });
  const call = (...urls: string[]) => ({ role: 'assistant' as const, text: '', calls: [{ id: 'c', name: 'news', args: '{}', result: { text: '', sources: urls.map(s) } }] });
  const items: Item[] = [{ role: 'user', text: 'news?' }, call('a', 'b'), call('b', 'c'), { role: 'assistant', text: 'Here.' }, { role: 'user', text: 'thanks' }, { role: 'assistant', text: 'Yes.' }];
  assert.deepEqual(sourcesAt(items, 3).map((x) => x.url), ['a', 'b', 'c']);
  assert.deepEqual([0, 1, 2, 5].map((i) => sourcesAt(items, i).length), [0, 0, 0, 0]);
});
