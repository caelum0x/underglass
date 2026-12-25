// The two typefaces the pictures are set in, fetched once at pinned versions into media/.cache.
// Both are under the SIL Open Font License 1.1 and are not copied into this repository.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, copyFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';

export const cache = join(dirname(fileURLToPath(import.meta.url)), '..', '.cache');

const PACKAGES = [
  {
    name: '@fontsource/jetbrains-mono@5.3.1',
    files: ['400', '500', '700'].map((w) => `jetbrains-mono-latin-${w}-normal.woff2`),
  },
  { name: '@fontsource-variable/inter@5.3.2', files: ['inter-latin-wght-normal.woff2'] },
];

export function fonts() {
  const folder = join(cache, 'fonts');
  mkdirSync(folder, { recursive: true });
  for (const { name, files } of PACKAGES) {
    if (files.every((file) => existsSync(join(folder, file)))) continue;
    const unpacked = join(cache, name.replace(/[^a-z0-9]+/g, '-'));
    mkdirSync(unpacked, { recursive: true });
    execFileSync('npm', ['pack', '--silent', name], { cwd: unpacked });
    const archive = readdirSync(unpacked).find((file) => file.endsWith('.tgz'));
    execFileSync('tar', ['-xzf', archive], { cwd: unpacked });
    for (const file of files) {
      copyFileSync(join(unpacked, 'package', 'files', file), join(folder, file));
    }
  }
}
