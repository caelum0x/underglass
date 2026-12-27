// Renders the film from the recordings into media/underglass.mp4, 1920x1080 at 30 frames a
// second, and a sheet of its frames for looking at. Needs Chrome and FFmpeg.
//
//   node media/film.mjs              the whole film
//   node media/film.mjs --sheet      only the sheet of frames, one every four seconds
//   node media/film.mjs --at=0,4.8   only the frames at these seconds

import { spawn, execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

import { browser } from './lib/browser.mjs';
import { cache, fonts } from './lib/fonts.mjs';
import { FPS, scenes } from './lib/scenes.mjs';
import { sound } from './lib/sound.mjs';

const media = dirname(fileURLToPath(import.meta.url));
const out = join(cache, 'film');
const sheetOnly = process.argv.includes('--sheet');
const stills = process.argv.find((a) => a.startsWith('--at='))?.slice(5).split(',').map(Number);

fonts();
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const chrome = await browser();
try {
  await chrome.size(1920, 1080, 1);
  await chrome.open(join(media, 'pages', 'film.html'));
  const data = {
    scenes: scenes(),
    sign: readFileSync(join(media, '..', 'brand', 'sign.svg'), 'utf8'),
    images: { how: pathToFileURL(join(media, '..', 'docs', 'pictures', 'how.png')).href },
  };
  const cues = await chrome.evaluate(`window.load(${JSON.stringify(data)})`);
  console.log(`film: ${cues.total} s`);

  if (stills) {
    for (const t of stills) {
      await chrome.evaluate(`window.render(${t})`);
      writeFileSync(join(out, `at-${t}.png`), await chrome.shot());
    }
  } else if (sheetOnly) {
    let count = 0;
    for (let t = 3; t < cues.total; t += 4) {
      await chrome.evaluate(`window.render(${t})`);
      count += 1;
      writeFileSync(join(out, `sheet-${String(count).padStart(3, '0')}.png`), await chrome.shot());
    }
    const rows = Math.ceil(count / 4);
    execFileSync('ffmpeg', [
      '-y', '-v', 'error', '-i', join(out, 'sheet-%03d.png'), '-frames:v', '1',
      '-vf', `scale=480:-1,tile=4x${rows}:padding=6:margin=6:color=0x555555`,
      join(out, 'sheet.png'),
    ]);
    console.log(join(out, 'sheet.png'));
  } else {
    const silent = join(out, 'picture.mp4');
    const encoder = spawn(
      'ffmpeg',
      ['-y', '-v', 'error', '-f', 'image2pipe', '-framerate', String(FPS), '-i', '-',
        '-c:v', 'libx264', '-preset', 'slow', '-crf', '20', '-pix_fmt', 'yuv420p', silent],
      { stdio: ['pipe', 'inherit', 'inherit'] },
    );
    let mark = null;
    let frame = null;
    for (let n = 0; n < Math.round(cues.total * FPS); n += 1) {
      const next = await chrome.evaluate(`window.render(${n / FPS})`);
      if (next !== mark) {
        mark = next;
        frame = await chrome.shot();
      }
      if (!encoder.stdin.write(frame)) await once(encoder.stdin, 'drain');
    }
    encoder.stdin.end();
    const [status] = await once(encoder, 'exit');
    if (status !== 0) throw new Error(`ffmpeg ended with ${status}`);

    const track = join(out, 'sound.wav');
    sound(track, cues.total, cues, 1 / FPS);
    execFileSync('ffmpeg', [
      '-y', '-v', 'error', '-i', silent, '-i', track, '-c:v', 'copy',
      '-af', 'loudnorm=I=-14:TP=-1.5:LRA=11', '-ar', '48000', '-c:a', 'aac', '-b:a', '128k',
      '-shortest', '-movflags', '+faststart', join(media, 'underglass.mp4'),
    ]);
    console.log('media/underglass.mp4');
  }
} finally {
  chrome.close();
}
