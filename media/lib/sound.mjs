// The film's sound: a voice (media/voice, an AI voice) that starts shortly after each scene does, and
// a soft click where a line that matters lands. No bed, no tones: what is not said is silent.

import { readFileSync, writeFileSync } from 'node:fs';

const RATE = 48000;
const VOICE_AFTER = 0.35;

/** The samples of a mono 16-bit WAV at RATE, without the silence at both ends. */
function speech(file) {
  const bytes = readFileSync(file);
  let at = 12;
  while (bytes.toString('latin1', at, at + 4) !== 'data') at += 8 + bytes.readUInt32LE(at + 4);
  const end = Math.min(bytes.length, at + 8 + bytes.readUInt32LE(at + 4));
  const wave = [];
  for (let i = at + 8; i + 1 < end; i += 2) wave.push(bytes.readInt16LE(i) / 32768);
  const loud = (value) => Math.abs(value) > 0.004;
  return wave.slice(wave.findIndex(loud), wave.findLastIndex(loud) + 1);
}

export function sound(file, seconds, { scenes, keys }, frame, voices) {
  const samples = new Float32Array(Math.ceil(seconds * RATE));
  const starts = [0, ...scenes.filter((at) => at > 0)];
  if (voices.length !== starts.length) throw new Error(`${voices.length} lines for ${starts.length} scenes`);
  voices.forEach((path, n) => {
    // A scene whose line is not spoken yet keeps its headline and its clicks.
    if (!path) return;
    const wave = speech(path);
    const from = starts[n] + VOICE_AFTER;
    const until = starts[n + 1] ?? seconds;
    if (from + wave.length / RATE > until) throw new Error(`line ${n + 1} runs into the next scene`);
    wave.forEach((value, i) => { samples[Math.round(from * RATE) + i] += value; });
  });
  // A key going down: 12 ms of noise, darker than white, far under the voice.
  let seed = 7;
  const noise = () => { seed = (seed * 16807) % 2147483647; return seed / 1073741823.5 - 1; };
  for (const at of keys) {
    let low = 0;
    const start = Math.round((at + frame) * RATE);
    for (let i = 0; i < 0.03 * RATE && start + i < samples.length; i += 1) {
      low += 0.35 * (noise() - low);
      samples[start + i] += 0.05 * Math.exp((-i / RATE) * 260) * low;
    }
  }

  const data = Buffer.alloc(44 + samples.length * 2);
  data.write('RIFF', 0);
  data.writeUInt32LE(36 + samples.length * 2, 4);
  data.write('WAVEfmt ', 8);
  data.writeUInt32LE(16, 16);
  data.writeUInt16LE(1, 20);
  data.writeUInt16LE(1, 22);
  data.writeUInt32LE(RATE, 24);
  data.writeUInt32LE(RATE * 2, 28);
  data.writeUInt16LE(2, 32);
  data.writeUInt16LE(16, 34);
  data.write('data', 36);
  data.writeUInt32LE(samples.length * 2, 40);
  samples.forEach((value, i) => {
    data.writeInt16LE(Math.round(Math.max(-1, Math.min(1, value)) * 32767), 44 + i * 2);
  });
  writeFileSync(file, data);
}
