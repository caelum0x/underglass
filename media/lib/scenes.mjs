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
  const stacks = only(shots.explain(), [
    /^underglass explain/,
    /^tokio-rt-worker \(pid \d+/,
    /schedule|wait_on_bit|ext4_(commit|setup|fill)_super/,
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
      for: 9,
      quick: true,
      head: 'The machine says nothing. Underglass says why.',
      sub: 'A virtax machine, read from its host. Nothing is installed in it.',
      shot: shots.opening(),
    },
    {
      for: 8,
      head: 'It began on 25 December.',
      sub: 'A machine here answered no command, and had no log to give.',
      shot: unanswered,
    },
    {
      for: 10.5,
      head: 'Its memory was still on the host.',
      sub: 'Read where it lies. No instruction runs in the machine.',
      shot: outside,
    },
    {
      for: 7.5,
      head: 'The reason was on the host, in one line.',
      sub: "virtax holds a machine's writes while its host is low on room.",
      shot: shots.reason(),
    },
    {
      for: 3.5,
      card: { sign: true, lines: ['Underglass'], small: 'That script, made into a tool.' },
    },
    {
      for: 8,
      head: "Three requests to virtax's host module, all of them reads.",
      sub: 'Raw memory becomes a kernel again: its banner, its page tables, its structures.',
      image: 'how',
    },
    {
      for: 10,
      head: 'A panicked kernel says why.',
      sub: 'Set to stay down (kernel.panic=0), it is read where it stopped.',
      shot: shots.panic(),
    },
    {
      for: 11,
      head: 'virtax restarts a panicked machine at once.',
      sub: 'The dead kernel is still in memory. Underglass tells it from the new one.',
      shot: shots.restart(),
    },
    {
      for: 9,
      head: 'Down to the function it waits in.',
      sub: 'Kernel stacks and unanswered disk requests of the machine that never came up.',
      shot: stacks,
    },
    {
      for: 9,
      head: 'The whole worker in one pass.',
      sub: '12 machines of 23 GiB: 486 MiB read, answered in 232 ms.',
      // Without the daemon's line about itself, the table is large enough to read.
      shot: only(shots.fleet(), [/^underglass top/, /^underglass 0/, /^MACHINE/, /mch_/, /^\d+ machines/, /^the whole pass/, /^the same pass/]),
    },
    {
      for: 9,
      head: 'What runs inside, without asking inside.',
      sub: '7 of 7 processes and kernel stacks equal /proc.',
      shot: inside,
    },
    {
      for: 11,
      head: 'A process that takes itself off the lists.',
      sub: "Shown on a changed copy of a real machine's memory. Not yet done inside a running machine.",
      shot: shots.hidden(),
    },
    {
      for: 8.5,
      card: {
        kicker: 'What it does not see',
        list: [
          'Attacks that change only data',
          'A rootkit that forges every view, or puts bytes back between scans',
          'Patched kernel code and planted secrets: no check for either',
          'Kernels other than the two builds of 6.18.66 on x86-64',
        ],
      },
    },
    {
      for: 5,
      card: { sign: true, lines: ['The machine says nothing.'], accent: 'We can still see why.', small: 'github.com/caelum0x/underglass' },
    },
  ];
}
