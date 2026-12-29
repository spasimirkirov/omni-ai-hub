import assert from 'node:assert/strict';
import fs from 'node:fs';
import test from 'node:test';
import { checkAssets, checkManifest, projectVersions } from './check-release.mjs';

const manifest = JSON.parse(fs.readFileSync(new URL('manifest.json', import.meta.url), 'utf8'));
const same = [manifest.version, manifest.version];

test('a release has exactly one zip: Pal Engine takes the first', () => {
  assert.deepEqual(checkAssets(['OmniAiHub-PalEngine-0.5.0.zip', 'Setup.exe']), []);
  assert.equal(checkAssets(['a.zip', 'b.ZIP']).length, 1);
  assert.equal(checkAssets(['Setup.exe']).length, 1);
});

test('the manifest is one Pal Engine installs over an older version', () => {
  assert.deepEqual(checkManifest(manifest, same), []);
  const broken = [
    { plugin_name: 'Omni AI Hub' },
    { plugin_type: 'tts_plugin' },
    { transport: { kind: 'cli' } },
    { executable: '' },
    { commands: { ...manifest.commands, serve: '--serve' } },
    { commands: { ...manifest.commands, open_settings: '' } },
    { capabilities: { services: ['chat'] } },
  ];
  for (const change of broken) {
    assert.equal(checkManifest({ ...manifest, ...change }, same).length, 1, JSON.stringify(change));
  }
});

test('every file names the same version', () => {
  assert.equal(checkManifest(manifest, ['0.0.1']).length, 1);
  assert.deepEqual(checkManifest(manifest, projectVersions()), []);
  assert.equal(projectVersions().length, 3);
});
