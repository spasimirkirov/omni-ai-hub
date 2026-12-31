// The list of voices, by language: some services have hundreds.
export interface Speaking { id: string; name: string; language?: string; gender?: string; /** One that speaks many. */ languages?: string[]; /** A condition in its licence. */ note?: string }

const short = (code = '') => code.split('-')[0]!.toLowerCase();
const names = new Intl.DisplayNames(['en'], { type: 'language' });
export const languageName = (code: string): string => { try { return names.of(code) ?? code; } catch { return code; } };
const spoken = (v: Speaking) => (v.languages ?? (v.language ? [v.language] : [])).map(short);

/** The user's own first, then by name. */
export const languagesOf = (voices: Speaking[], mine: string): string[] =>
  [...new Set(voices.flatMap(spoken))].sort((a, b) => Number(b === short(mine)) - Number(a === short(mine)) || languageName(a).localeCompare(languageName(b)));

/** Those that speak it, first the ones without a condition in their licence. */
export const speaking = (voices: Speaking[], language: string): Speaking[] =>
  voices.filter((v) => spoken(v).includes(short(language))).sort((a, b) => Number(!!a.note) - Number(!!b.note));

/** One of the user's own language, or an English one, or the first. */
export const firstVoice = (voices: Speaking[], mine: string): string =>
  (voices.find((v) => v.language === mine) ?? voices.find((v) => v.language && short(v.language) === short(mine)) ?? voices.find((v) => v.language === 'en-US') ?? voices[0])?.id ?? '';

/** The user's own language first, then by name. Voices that tell no language are one group without a name. */
export function byLanguage(voices: Speaking[], mine: string): [string, Speaking[]][] {
  const groups = new Map<string, Speaking[]>();
  for (const v of voices) groups.set(v.language ?? '', [...(groups.get(v.language ?? '') ?? []), v]);
  const own = (code: string) => (short(code) === short(mine) ? 0 : 1);
  return [...groups].map(([code, list]): [string, string, Speaking[]] => [code, code && languageName(code), list])
    .sort((a, b) => own(a[0]) - own(b[0]) || a[1].localeCompare(b[1])).map(([, label, list]) => [label, list]);
}
