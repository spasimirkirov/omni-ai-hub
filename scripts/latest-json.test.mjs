import assert from 'node:assert/strict';
import test from 'node:test';
import { latestJson } from './latest-json.mjs';

const files = {
  'OmniAiHub_0.7.0_x64-setup.exe.sig': 'win', 'OmniAiHub_0.7.0_amd64.AppImage.sig': 'img', 'OmniAiHub_0.7.0_amd64.deb.sig': 'deb',
  'OmniAiHub.app.tar.gz.sig': 'mac\n',
};
const names = [...Object.keys(files), ...Object.keys(files).map((n) => n.slice(0, -4)), 'OmniAiHub_0.7.0_aarch64.dmg'];
const make = (list) => latestJson({ version: '0.7.0', repo: 'me/hub', names: list, read: (n) => files[n], date: '2027-01-02T03:04:05Z' });

test('every kind of installer finds its own file and signature', () => {
  const { version, pub_date, platforms } = make(names);
  assert.deepEqual([version, pub_date], ['0.7.0', '2027-01-02T03:04:05Z']);
  assert.deepEqual(Object.fromEntries(Object.entries(platforms).map(([k, v]) => [k, v.signature])), {
    'windows-x86_64': 'win', 'linux-x86_64': 'img', 'linux-x86_64-deb': 'deb', 'darwin-aarch64': 'mac',
  });
  assert.equal(platforms['windows-x86_64'].url, 'https://github.com/me/hub/releases/download/v0.7.0/OmniAiHub_0.7.0_x64-setup.exe');
});

test('a release for Windows alone is announced for Windows', () => {
  assert.deepEqual(Object.keys(make(names.filter((n) => n.includes('setup.exe'))).platforms), ['windows-x86_64']);
});

test('a release with a file or a signature missing is not announced', () => {
  for (const missing of ['OmniAiHub_0.7.0_x64-setup.exe', 'OmniAiHub_0.7.0_x64-setup.exe.sig', 'OmniAiHub.app.tar.gz']) {
    assert.throws(() => make(names.filter((n) => n !== missing)), /missing/, missing);
  }
  assert.throws(() => make([...names, 'Other_x64-setup.exe', 'Other_x64-setup.exe.sig']), /more than one/);
});
