import assert from 'node:assert/strict';
import test from 'node:test';
import { FIND, askFor, byHand, find, getTool, notHere, ready, told, usable } from './mcp.ts';
import type { ToolOffer, ToolServer } from './types.ts';

const server = (id: string, tools: [string, string, boolean?][], on = true) => ({ id, name: id, on, tools: tools.map(([name, about, is = true]) => ({ name, about, title: '', call: `${id}__${name}`, input: {}, on: is })) }) as unknown as ToolServer;
const many = server('blender', Array.from({ length: 20 }, (_, i) => [`tool_${i}`, i === 7 ? 'Renders the scene to a picture' : 'Other'] as [string, string]));

test('only what is on in this chat is told', () => {
  const all = ready([server('a', [['x', ''], ['y', '', false]]), server('b', [['z', '']]), server('c', [['w', '']], false)], ['a', 'c']);
  assert.deepEqual(told(all, new Set()).map((t) => t.function.name), ['a__x']);
});

test('many tools are found first', () => {
  const all = ready([many], ['blender']);
  assert.deepEqual(told(all, new Set()).map((t) => t.function.name), [FIND]);
  assert.deepEqual(find(all, 'render a picture').map((t) => t.name), ['tool_7']);
  assert.equal(find(all, 'blender__tool_3')[0]!.name, 'tool_3');
  assert.deepEqual(find(all, '?!'), []);
  assert.deepEqual(told(all, new Set(['blender__tool_7'])).map((t) => t.function.name), [FIND, 'blender__tool_7']);
});

test('every tool that is on can be used, except one that cannot start', () => {
  const is = (id: string, state: string, on = true) => ({ ...server(id, [], on), status: { state } }) as unknown as ToolServer;
  assert.deepEqual(usable([is('runs', 'ready'), is('sleeps', ''), is('off', 'ready', false), is('broken', 'failed'), is('asks', 'sign_in')]), ['runs', 'sleeps']);
});

test('the model can ask for a tool that is missing, and the user sees what will run', () => {
  const offer = (id: string, more = {}) => ({ id, name: id, about: `Does ${id}.`, by: 'Somebody', note: 'Mind this.', steps: [], program: 'npx', args: ['-y', 'x@1.0.0'], url: '', ...more }) as unknown as ToolOffer;
  const ready_ = [offer('files'), offer('gmail', { url: 'https://mail.example/mcp', steps: ['Sign in.'] }), offer('comfyui'), offer('blender-lab', { name: 'Blender', program: '', steps: ['Get it.'] })];
  const left = notHere({ ready: ready_, servers: [{ ...server('f', []), ready: 'files' }, { ...server('b', []), name: 'Blender' }] });
  assert.deepEqual(left.map((o) => o.id), ['gmail']);
  assert.deepEqual(notHere({ ready: ready_, servers: [] }).map((o) => [o.id, byHand(o)]), [['files', false], ['gmail', false], ['blender-lab', true]]);
  assert.match(askFor(ready_[3]!), /from their page[\s\S]*How:\n1\. Get it/);
  assert.match(getTool(left)[0]!.function.description, /gmail \(Does gmail\.\)/);
  assert.deepEqual(getTool([]), []);
  assert.match(askFor(ready_[0]!), /npx -y x@1\.0\.0/);
  assert.match(askFor(ready_[1]!), /mail\.example[\s\S]*1\. Sign in\./);
});
