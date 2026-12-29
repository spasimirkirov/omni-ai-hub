// Refuses a release that Pal Engine could not install or update to. Its updater takes the first
// .zip of the latest release and installs it only under the plugin_name it knows
// (integration-updater-service.js and official-integrations.js in pal-engine-app).
// Usage: node integrations/pal-engine/check-release.mjs <folder with the files to publish>
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), '../..');
const read = (file) => fs.readFileSync(path.join(ROOT, file), 'utf8');

/** Stays until Pal Engine knows the integration under its new name too. */
const PLUGIN_NAME = 'LM API Manager';
const SERVICES = ['chat', 'vision', 'tts', 'images', 'stt'];

export function checkAssets(names) {
  const zips = names.filter((name) => /\.zip$/i.test(name));
  return zips.length === 1 ? [] : [`A release needs exactly one .zip, found ${zips.length}: ${zips.join(', ') || 'none'}`];
}

export function checkManifest(manifest, versions) {
  const errors = [];
  const need = (ok, message) => { if (!ok) errors.push(message); };
  need(manifest.plugin_name === PLUGIN_NAME, `plugin_name must stay "${PLUGIN_NAME}"`);
  need(manifest.plugin_type === 'llm_plugin', 'plugin_type must be "llm_plugin"');
  need(manifest.transport?.kind === 'http' && manifest.transport?.protocol === 'openai', 'transport must be http / openai');
  need(!!manifest.executable, 'executable is missing');
  need(manifest.commands?.serve === '--serve --parent-pid {parent_pid}', 'commands.serve changed');
  need(manifest.commands?.open_settings === '--settings', 'commands.open_settings changed');
  need(SERVICES.every((s) => manifest.capabilities?.services?.includes(s)), `capabilities.services must hold ${SERVICES.join(', ')}`);
  need(versions.every((v) => v === manifest.version), `Versions differ: manifest ${manifest.version}, others ${versions.join(', ')}`);
  return errors;
}

export function projectVersions() {
  return [
    JSON.parse(read('package.json')).version,
    JSON.parse(read('src-tauri/tauri.conf.json')).version,
    /^version = "(.+)"$/m.exec(read('src-tauri/Cargo.toml'))[1],
  ];
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const folder = process.argv[2];
  if (!folder) {
    console.error('Usage: node integrations/pal-engine/check-release.mjs <folder>');
    process.exit(1);
  }
  const errors = [...checkAssets(fs.readdirSync(folder)), ...checkManifest(JSON.parse(read('integrations/pal-engine/manifest.json')), projectVersions())];
  for (const error of errors) console.error(`error: ${error}`);
  if (errors.length) process.exit(1);
  console.log('Pal Engine can install this release');
}
