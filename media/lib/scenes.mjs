// The film, scene by scene: what is said and what is shown, and for how long. STORYBOARD.md
// describes the same scenes for a reader; times are seconds from the start.

import * as shots from './shots.mjs';

export const FPS = 30;

/** The rows of a shot that hold `patterns`, kept in the shot's order, with its gaps. */
function only(shot, patterns) {
  const kept = shot.rows.filter(
    (row) => row.kind === 'gap' || patterns.some((pattern) => pattern.test(row.text)),
  );
  return { ...shot, rows: kept.filter((row, i) => !(row.kind === 'gap' && kept[i - 1]?.kind === 'gap')) };
}

const split = (shot, pattern) => {
  const at = shot.rows.findIndex((row) => pattern.test(row.text));
  if (at < 0) throw new Error(`no row like ${pattern}`);
  return [
    { ...shot, rows: shot.rows.slice(0, at).filter((row) => row.kind !== 'gap') },
    { ...shot, rows: shot.rows.slice(at) },
  ];
};

export function scenes() {
  const [unanswered, outside] = split(shots.silent(), /^the same minute/);
  const explain = only(shots.explain(), [
    /^underglass explain/,
    /^This machine/,
    /^The host has not/,
    /^\d+ tasks? /,
    /^Its init/,
    /^tokio-rt-worker \(pid 58/,
    /io_schedule|bit_wait_io|ext4_(commit|setup|fill)_super/,
    /^disk vda/,
    /write of 4096/,
  ]);
  const inside = only(shots.inside(), [
    /^underglass proc/,
    /^process|^parent|^command line|^open files|socket:|^kernel stack/,
    /__schedule|inet_csk_accept|inet_accept|do_accept|accept4/,
  ]);
  return [
    {
      for: 4.5,
      card: { kicker: '25 December 2026, 02:59 UTC', lines: ['A virtax machine is made.'], small: '2 GiB of memory. Its only job: sleep 86400.' },
    },
    {
      for: 12,
      head: 'It does not answer.',
      sub: 'Not to a command, and it has no log to give.',
      shot: unanswered,
    },
    { for: 6.5, card: { lines: ['The machine says nothing.'], accent: 'We can still see why.' } },
    {
      for: 15,
      head: 'Its memory is still there.',
      sub: 'Read on the host, where it lies. No instruction runs in the machine.',
      shot: outside,
    },
    {
      for: 8.5,
      head: 'The reason was on the host, in one line.',
      sub: "virtax holds a machine's writes while its host is low on room.",
      shot: shots.reason(),
    },
    {
      for: 6.5,
      card: { sign: true, lines: ['Underglass'], small: 'That script, made into a tool: running virtax machines, read from outside.' },
    },
    {
      for: 23,
      head: 'One command says why.',
      sub: "Reproduced on purpose: the host's disk was filled, then a second machine started.",
      shot: explain,
    },
    {
      for: 13.5,
      head: "Three requests to virtax's host module, all of them reads.",
      sub: 'Raw memory becomes a kernel again: its banner, its page tables, its structures.',
      image: 'how',
    },
    {
      for: 15,
      head: 'The whole worker in one pass.',
      sub: '8 machines of 15 GiB: 297 MiB read, answered in 288 ms.',
      shot: shots.fleet(),
    },
    {
      for: 14,
      head: 'What runs inside, without asking inside.',
      sub: '7 of 7 processes and kernel stacks equal /proc. 10 of 10 scans quiet while 4,311 processes started.',
      shot: inside,
    },
    {
      for: 17,
      head: 'A process that takes itself off the lists.',
      sub: "Shown on a changed copy of a real machine's memory. Not yet done inside a running machine.",
      shot: shots.hidden(),
    },
    {
      for: 10,
      head: 'It can only read.',
      sub: 'The daemon holds no capability; seccomp refuses every other ioctl, sockets and programs.',
      shot: shots.lockdown(),
    },
    {
      for: 11,
      card: {
        kicker: 'What it does not see',
        list: [
          'Attacks that change only data',
          'A rootkit that forges every view, or puts bytes back between scans',
          'Patched kernel code and planted secrets: no check for either yet',
          'Kernels other than the pinned 6.18.66 on x86-64',
        ],
      },
    },
    {
      for: 9,
      card: { sign: true, lines: ['The machine says nothing.'], accent: 'We can still see why.', small: 'github.com/caelum0x/underglass' },
    },
  ];
}
