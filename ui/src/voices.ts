// The list of voices, by language: some services have hundreds.
export interface Speaking { id: string; name: string; language?: string; gender?: string }

const short = (code = '') => code.split('-')[0]!.toLowerCase();

/** One of the user's own language, or an English one, or the first. */
export const firstVoice = (voices: Speaking[], mine: string): string =>
  (voices.find((v) => v.language === mine) ?? voices.find((v) => v.language && short(v.language) === short(mine)) ?? voices.find((v) => v.language === 'en-US') ?? voices[0])?.id ?? '';

/** The user's own language first, then by name. Voices that tell no language are one group without a name. */
export function byLanguage(voices: Speaking[], mine: string): [string, Speaking[]][] {
  const names = new Intl.DisplayNames(['en'], { type: 'language' });
  const name = (code: string) => { try { return names.of(code) ?? code; } catch { return code; } };
  const groups = new Map<string, Speaking[]>();
  for (const v of voices) groups.set(v.language ?? '', [...(groups.get(v.language ?? '') ?? []), v]);
  const own = (code: string) => (short(code) === short(mine) ? 0 : 1);
  return [...groups].map(([code, list]): [string, string, Speaking[]] => [code, code && name(code), list])
    .sort((a, b) => own(a[0]) - own(b[0]) || a[1].localeCompare(b[1])).map(([, label, list]) => [label, list]);
}
