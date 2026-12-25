// The film's sound, computed: a low two-note bed, a soft knock where a scene begins and a small
// tick where a line that matters lands, one frame after its picture. No samples, no voice.

import { writeFileSync } from 'node:fs';

const RATE = 48000;

export function sound(file, seconds, { scenes, keys }, frame) {
  const samples = new Float32Array(Math.ceil(seconds * RATE));
  const add = (at, length, wave) => {
    const start = Math.round(at * RATE);
    for (let i = 0; i < length * RATE && start + i < samples.length; i += 1) {
      samples[start + i] += wave(i / RATE);
    }
  };
  // The bed: a fifth, far down, breathing slowly.
  add(0, seconds, (t) => {
    const edge = Math.min(1, t / 3, (seconds - t) / 3);
    const breath = 0.75 + 0.25 * Math.sin((2 * Math.PI * t) / 11);
    const tone = Math.sin(2 * Math.PI * 110 * t) + 0.6 * Math.sin(2 * Math.PI * 164.81 * t);
    return 0.045 * edge * breath * tone;
  });
  for (const at of scenes) {
    add(at + frame, 0.5, (t) => 0.22 * Math.exp(-t * 11) * Math.sin(2 * Math.PI * (70 - 25 * t) * t));
  }
  for (const at of keys) {
    add(at + frame, 0.08, (t) => 0.07 * Math.exp(-t * 70) * Math.sin(2 * Math.PI * 1568 * t));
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
