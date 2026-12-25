// Reads media/recordings/ and picks lines out of them. Every line a picture or the film shows
// comes through here, so none of them is typed by hand; a line that is gone is an error.

import { readFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

const folder = join(dirname(fileURLToPath(import.meta.url)), '..', 'recordings');

export function recording(name) {
  const lines = readFileSync(join(folder, `${name}.txt`), 'utf8').split('\n');
  const source = lines.find((line) => line.startsWith('# https://'))?.slice(2) ?? '';
  const body = lines.filter((line) => !line.startsWith('# ') && !line.startsWith('$ '));
  const at = (pattern, from = 0) => {
    const found = body.findIndex((line, index) => index >= from && pattern.test(line));
    if (found < 0) throw new Error(`${name}.txt has no line like ${pattern}`);
    return found;
  };
  return {
    run: source.split('/').pop(),
    /** The first line that matches. */
    line: (pattern) => body[at(pattern)],
    /** Every line that matches, in order. */
    lines: (pattern) => {
      at(pattern);
      return body.filter((line) => pattern.test(line));
    },
    /** `count` lines from the first that matches. */
    from: (pattern, count) => {
      const start = at(pattern);
      return body.slice(start, start + count);
    },
  };
}

/** A row of a terminal: what it says and how it is weighed. */
export const row = (text, kind = 'text') => ({ text, kind });
export const rows = (lines, kind = 'text') => lines.map((line) => row(line, kind));
export const prompt = (command) => row(command, 'prompt');
export const note = (text) => row(text, 'note');
export const gap = () => row('', 'gap');
