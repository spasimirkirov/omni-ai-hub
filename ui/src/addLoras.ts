import type { LorasView } from './types.ts';

/** What the user reads after adding their own; a file that says it is for another model goes there. */
export function addedText(got: { id: string; for: string }[], base: string, bases: LorasView['bases']): string {
  const elsewhere = got.filter((l) => base && l.for !== base);
  const lost = got.filter((l) => !l.for);
  const names = (list: { id: string }[]) => list.map((l) => l.id).join(', ');
  if (lost.length) return `Added: ${names(got)}. The Hub cannot tell which model ${names(lost)} is for: say it under Not recognised, Change.`;
  if (elsewhere.length) return `Added. ${elsewhere.map((l) => `${l.id} is for ${bases.find(([id]) => id === l.for)?.[1] ?? l.for}`).join(', ')}, as its file says, so you find it there.`;
  return `Added: ${names(got)}. Turn it on to use it.`;
}
