// The terminals the README, the documents and the film show, each made of recorded lines.

import { recording, row, rows, prompt, note, gap } from './recordings.mjs';

const MACHINE = 'mch_372643cd062be4b19c99';

/** The machine of 25 December, as the outside world saw it. */
export function silent() {
  const r = recording('silent');
  return {
    title: '25 December, 02:59 UTC',
    source: `lines of run ${r.run}`,
    rows: [
      prompt(`vx machine exec ${MACHINE} -- true`),
      note('tried eight times; then the script gave up and printed'),
      row(r.line(/^answers from inside/)),
      prompt(`vx machine logs ${MACHINE}`),
      ...rows(r.from(/^error: the machine cannot/, 2)),
      gap(),
      note('the same minute, from the host: its memory read where it lies'),
      prompt(`sudo python3 -I killers/k1.py scan virtax-${MACHINE}`),
      row(r.line(/^own layer/)),
      row(r.line(/^read /), 'key'),
      prompt(`sudo python3 -I killers/k1.py near virtax-${MACHINE} 'starting the library'`),
      row(r.line(/virtax_init \|/).replace(/\s+/g, ' '), 'key'),
    ],
  };
}

/** What the host's journal said, once, between other lines. */
export function reason() {
  const r = recording('silent');
  const line = r.line(/room: the disk's writes wait for room/);
  return {
    title: "the worker's journal",
    source: `lines of run ${r.run}`,
    rows: [
      prompt("journalctl -u 'virtax-worker*' -n 120"),
      note('one line of the hundred and twenty'),
      row(line.replace(/ volume=\S+/, '').replace(/ why=.*/, '')),
      row(`    ${line.match(/why=.*/)[0].replace(/,\s*$/, '')}`, 'key'),
    ],
  };
}

export function explain() {
  const r = recording('explain-stuck');
  return {
    title: 'underglass explain stuck.mem',
    source: `memory kept by run ${r.run}`,
    rows: [
      prompt('underglass explain stuck.mem'),
      ...rows(r.from(/^This machine is waiting/, 5), 'key'),
      gap(),
      row(r.line(/^tokio-rt-worker \(pid 58/)),
      ...rows(r.from(/^tokio-rt-worker \(pid 58/, 16).slice(1), 'dim'),
      gap(),
      row(r.line(/^disk vda/)),
      row(r.line(/write of 4096 bytes/), 'key'),
      gap(),
      row(r.line(/^the last lines of its kernel log/)),
      ...rows(r.lines(/virtax_guest/), 'dim'),
    ],
  };
}

/** A machine hung on purpose on 27 December, on the kernel virtax ships that day. */
export function live() {
  const r = recording('live-hang');
  return {
    title: 'underglass explain',
    source: 'a test guest under QEMU on virtax 0.1.23’s kernel, its disk made to stop answering',
    rows: [
      prompt('underglass explain hang.mem'),
      ...rows(r.from(/^This machine is waiting/, 3), 'key'),
      gap(),
      row(r.line(/^busybox \(pid/)),
      ...rows(r.from(/^busybox \(pid/, 7).slice(1), 'dim'),
      gap(),
      row(r.line(/^disk vda/)),
      ...rows(r.lines(/write of \d+ bytes/), 'key'),
    ],
  };
}

export function console_() {
  const r = recording('console-stuck');
  return {
    title: 'underglass console stuck.mem',
    source: `memory kept by run ${r.run}`,
    rows: [
      prompt('underglass console stuck.mem'),
      row(r.line(/^== ttyS0/), 'dim'),
      ...r.lines(/ INFO /).map((line) =>
        row(line.replace(/(library|gateway)=\S+.*/, '').trimEnd()),
      ),
    ],
  };
}

export function fleet() {
  const r = recording('daemon');
  return {
    title: 'underglass top --once',
    source: `run ${r.run}, a virtax worker`,
    rows: [
      prompt('underglass top --once'),
      ...rows(r.from(/^underglass 0\.1\.0/, 2), 'dim'),
      row(r.line(/^MACHINE/), 'dim'),
      ...rows(r.lines(/^(└ )?mch_/)),
      gap(),
      note('the same pass, counted by proof/daemon.sh'),
      row(r.line(/^\d+ machines, /), 'key'),
      row(r.line(/^the whole pass/), 'key'),
    ],
  };
}

export function hidden() {
  const table = recording('ps-hidden');
  const said = recording('hidden');
  const clean = recording('hidden-clean');
  return {
    title: 'a process taken out of its lists',
    source: `a changed copy of memory kept by run ${table.run}`,
    rows: [
      prompt('underglass ps hidden.mem'),
      row(table.line(/^PID/), 'dim'),
      ...table
        .from(/^62 /, 7)
        .map((line) => row(line, line.includes('HIDDEN') ? 'key' : 'text')),
      gap(),
      prompt('underglass hidden hidden.mem'),
      row(said.line(/missing from/), 'key'),
      gap(),
      note('the machine as it was'),
      prompt('underglass hidden machine.mem'),
      row(clean.line(/^nothing hidden/)),
    ],
  };
}

export function inside() {
  const r = recording('proc');
  return {
    title: 'underglass proc machine.mem 67',
    source: `memory kept by run ${r.run}`,
    rows: [
      prompt('underglass proc machine.mem 67'),
      ...rows(r.from(/^process /, 2)),
      row(r.line(/^command line/)),
      gap(),
      row(r.line(/^open files/), 'dim'),
      ...rows(r.from(/^ +0 \/dev\/null/, 3)),
      ...rows(r.from(/^ +3 socket/, 2), 'key'),
      gap(),
      row(r.line(/^kernel stack/), 'dim'),
      ...rows(r.from(/^ +__schedule/, 8), 'dim'),
    ],
  };
}

export function lockdown() {
  const r = recording('daemon');
  return {
    title: 'underglass sandbox',
    source: `run ${r.run}, a virtax worker`,
    rows: [
      prompt('sudo underglass sandbox'),
      ...rows(r.lines(/^HOLDS/)),
      row(r.line(/lock-down holds on this kernel/), 'key'),
    ],
  };
}

const claim = (line) => line.replace(/ {2}[[({].*$/, '');

export function proof() {
  const r = recording('objects');
  return {
    title: 'proof/objects.sh',
    source: `run ${r.run}, a virtax worker`,
    rows: [
      prompt('bash proof/objects.sh target/release tamper'),
      // Each claim without the values the script prints after it.
      ...rows(r.lines(/^PASS {2}(ps:|stacks|sockets|bpf|lsmod: the|code:)/).map(claim)),
      row(r.line(/processes were started/), 'key'),
      row(r.line(/^PASS {2}ten scans/), 'key'),
      ...rows(r.lines(/^PASS {2}(it is said|with its init|and the blocked)/)),
      row(r.line(/^PROVEN/), 'key'),
    ],
  };
}
