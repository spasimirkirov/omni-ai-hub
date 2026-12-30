// A picture or a video that was not made: what the user sees, and what the model is told to do about it.
import type { Result } from './agent.ts';

/** What ComfyUI itself said, in its own words. The other messages are the Hub's and say what to do. */
const RAW = /ComfyUI (failed in|did not take the workflow)/i;

/** The words to search for. Without the folders of this computer: they can hold the name of the user. */
export function toSearch(problem: string): string {
  const clean = problem.replace(/(?:[a-z]:|\\)\\[^\n"'<>|]*[\\/]/gi, '').replace(/\/(?:home|Users)\/[^\s"']*\//g, '').replace(/\s+/g, ' ').trim().slice(0, 200);
  return /comfyui/i.test(clean) ? clean : `ComfyUI ${clean}`;
}

/** `search`: the name of a tool that searches the web, if there is one. */
export function trouble(what: 'picture' | 'video', problem: string, search?: string): Result {
  const steps = [
    `FAILED. No ${what} was made and the user sees none: never say that it is done or sent.`,
    `The reason: ${problem}`,
    RAW.test(problem) && (search
      ? `If you do not know for certain what this means, first call ${search} with the words "${toSearch(problem)}" and nothing about the ${what} itself.`
      : 'If you do not know for certain what this means, say so, do not guess.'),
    `Then tell the user, in their language and in a few simple words, what is wrong and what they can do. Do not try the same thing again by yourself.`,
  ];
  return { failed: true, trouble: problem, text: steps.filter(Boolean).join('\n') };
}
