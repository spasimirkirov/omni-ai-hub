// Makes latest.json, which installed apps read to find a new version (src-tauri/src/update.rs).
//   node scripts/latest-json.mjs <folder with the installers and their .sig files> <version> <owner/repo>
// The signatures go into it, so the .sig files are removed from the folder: they are not published.
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

// Windows must be there; the others only when they are built.
// The names the updater looks for, and what our files for them end with.
const PLATFORMS = {
  'windows-x86_64': '_x64-setup.exe', 'linux-x86_64': '_amd64.AppImage', 'linux-x86_64-deb': '_amd64.deb', 'darwin-aarch64': '.app.tar.gz',
};

export function latestJson({ version, repo, names, read, date }) {
  const platforms = {};
  for (const [platform, ending] of Object.entries(PLATFORMS)) {
    const files = names.filter((n) => n.endsWith(ending));
    if (files.length > 1) throw new Error(`${platform}: more than one file ends with ${ending}`);
    if (!files.length && platform !== 'windows-x86_64' && !names.some((n) => n.endsWith(`${ending}.sig`))) continue;
    if (!files.length || !names.includes(`${files[0]}.sig`)) throw new Error(`${platform}: the file or its signature is missing (${ending})`);
    platforms[platform] = {
      signature: read(`${files[0]}.sig`).trim(),
      url: `https://github.com/${repo}/releases/download/v${version}/${files[0]}`,
    };
  }
  return { version, pub_date: date, platforms };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [folder, version, repo] = process.argv.slice(2);
  if (!folder || !version || !repo) {
    console.error('Usage: node scripts/latest-json.mjs <folder> <version> <owner/repo>');
    process.exit(2);
  }
  const names = fs.readdirSync(folder);
  const read = (name) => fs.readFileSync(path.join(folder, name), 'utf8');
  const latest = latestJson({ version, repo, names, read, date: new Date().toISOString() });
  fs.writeFileSync(path.join(folder, 'latest.json'), `${JSON.stringify(latest, null, 2)}\n`);
  names.filter((n) => n.endsWith('.sig')).forEach((n) => fs.rmSync(path.join(folder, n)));
  console.log(`latest.json: ${Object.keys(latest.platforms).join(', ')}`);
}
