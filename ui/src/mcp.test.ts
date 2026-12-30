import assert from 'node:assert/strict';
import test from 'node:test';
import { FIND, find, onIn, ready, told } from './mcp.ts';
import type { ToolServer } from './types.ts';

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

test('a tool that runs is on in a chat until it is turned off there', () => {
  const is = (id: string, state: string, on = true) => ({ ...server(id, [], on), status: { state } }) as unknown as ToolServer;
  const all = [is('runs', 'ready'), is('begins', 'starting'), is('sleeps', ''), is('off', 'ready', false)];
  assert.deepEqual(onIn({ tools: [], off: [] }, all), ['runs', 'begins']);
  assert.deepEqual(onIn({ tools: ['sleeps', 'gone'], off: ['runs'] }, all), ['begins', 'sleeps']);
});
