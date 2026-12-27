// Speaks voice/script.json, one file a scene, into voice/01.ogg and so on. The files are kept in the
// repository, so the film renders without this step. An AI voice (Deepgram Aura-2).
//
//   DEEPGRAM_API_KEY=... node media/voice.mjs [voice]

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const folder = join(dirname(fileURLToPath(import.meta.url)), 'voice');
const model = process.argv[2] ?? 'aura-2-arcas-en';
const lines = JSON.parse(readFileSync(join(folder, 'script.json'), 'utf8'));
// How the two names are written for the voice, so that they are heard right.
const spoken = (text) => text.replace(/virtax/gi, 'Veer-tacks').replace(/Underglass/g, 'Under Glass');
await Promise.all(lines.map(async (text, i) => {
  const answer = await fetch(`https://api.deepgram.com/v1/speak?model=${model}&encoding=linear16&container=wav&sample_rate=48000`, {
    method: 'POST',
    headers: { Authorization: `Token ${process.env.DEEPGRAM_API_KEY}`, 'Content-Type': 'application/json' },
    body: JSON.stringify({ text: spoken(text) }),
  });
  if (!answer.ok) throw new Error(`line ${i + 1}: ${answer.status}`);
  execFileSync('ffmpeg', ['-y', '-v', 'error', '-i', '-', '-c:a', 'libopus', '-b:a', '96k', join(folder, `${String(i + 1).padStart(2, '0')}.ogg`)], { input: Buffer.from(await answer.arrayBuffer()) });
}));
console.log(`${lines.length} lines, ${model}`);
