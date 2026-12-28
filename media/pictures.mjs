// Draws the pictures of the README and the documents, and the two covers, from the recordings.
//
//   node media/pictures.mjs

import { writeFileSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { browser } from './lib/browser.mjs';
import { fonts } from './lib/fonts.mjs';
import { gap } from './lib/recordings.mjs';
import * as shots from './lib/shots.mjs';

const media = dirname(fileURLToPath(import.meta.url));
const pictures = join(media, '..', 'docs', 'pictures');
const brand = join(media, '..', 'brand');

const STILLS = {
  opening: shots.opening,
  panic: shots.panic,
  restart: shots.restart,
  silent: shots.silent,
  reason: shots.reason,
  explain: shots.explain,
  console: shots.console_,
  fleet: shots.fleet,
  hidden: shots.hidden,
  inside: shots.inside,
  lockdown: shots.lockdown,
  proof: shots.proof,
  memory: shots.memory,
  between: shots.between,
  odd: shots.odd,
  address: shots.address,
  starved: shots.starved,
};

/** What the covers show: the answer, short enough to read on a phone. */
function answer() {
  const full = shots.explain();
  const keys = full.rows.filter((r) => r.kind === 'key');
  const stack = full.rows.filter((r) => /bit_wait_io|ext4_commit_super|ext4_fill_super/.test(r.text));
  const short = (r) => ({
    ...r,
    text: r.text.replace('Its init (pid 1) is stuck in it: its thread', 'Its init is stuck: thread'),
  });
  return { title: 'a machine that never came up', source: '', rows: [full.rows[0], gap(), ...keys.slice(0, 3).map(short), gap(), ...stack] };
}

const WIDTH = 1180;
fonts();
const chrome = await browser();
try {
  await chrome.size(WIDTH, 800, 2);
  await chrome.open(join(media, 'pages', 'terminal.html'));
  for (const [name, shot] of Object.entries(STILLS)) {
    await chrome.size(WIDTH, 800, 2);
    const height = await chrome.evaluate(`window.show(${JSON.stringify(shot())})`);
    await chrome.size(WIDTH, height, 2);
    writeFileSync(join(pictures, `${name}.png`), await chrome.shot());
    console.log(`docs/pictures/${name}.png`);
  }

  await chrome.size(WIDTH, 560, 2);
  await chrome.open(join(media, 'pages', 'how.html'));
  const tall = await chrome.evaluate(
    'document.fonts.ready.then(() => Math.ceil(document.body.getBoundingClientRect().height))',
  );
  await chrome.size(WIDTH, tall, 2);
  writeFileSync(join(pictures, 'how.png'), await chrome.shot());
  console.log('docs/pictures/how.png');

  const sign = readFileSync(join(brand, 'sign.svg'), 'utf8');
  const source = `memory of a machine on a virtax worker, 27 December 2026, run ${shots.explain().source.split(' ').pop()}`;
  const cover = JSON.stringify({ sign, shot: answer(), source });
  for (const [name, width, height] of [
    ['cover', 1920, 1080],
    ['card', 1200, 630],
  ]) {
    await chrome.size(width, height, 1);
    await chrome.open(join(media, 'pages', 'cover.html'));
    await chrome.evaluate(`window.show(${cover})`);
    writeFileSync(join(brand, `${name}.png`), await chrome.shot());
    console.log(`brand/${name}.png`);
  }
} finally {
  chrome.close();
}
