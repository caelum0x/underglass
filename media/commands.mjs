// Writes docs/commands/, one page a command: the words are ours, the options are what the built
// program prints for --help, and the example is a recording.
//
//   cargo build --release -p ug-cli -p ug-objects -p ug-account
//   node media/commands.mjs FOLDER-of-the-built-programs

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const media = dirname(fileURLToPath(import.meta.url));
const pages = join(media, '..', 'docs', 'commands');
const built = resolve(process.argv[2] ?? join(media, '..', 'target', 'release'));

const recorded = (name, keep = 40) => {
  const lines = readFileSync(join(media, 'recordings', `${name}.txt`), 'utf8').trimEnd().split('\n');
  // A recording made from a run names it; another says in its second line what it is of.
  const source = (lines.find((line) => line.startsWith('# https://')) ?? lines[1]).slice(2);
  const body = lines.filter((line) => !line.startsWith('#'));
  while (body[0] === '') body.shift();
  const shown = body.slice(0, keep);
  if (body.length > keep) shown.push(`… ${body.length - keep} more lines`);
  return { source, text: shown.join('\n') };
};

const some = (name, pattern, keep = 30) => {
  const all = recorded(name, Infinity);
  return { ...all, text: all.text.split('\n').filter((l) => pattern.test(l)).slice(0, keep).join('\n') };
};

// group, name, what it is for, what to know, example
const COMMANDS = [
  ['A machine that answers nothing', 'explain',
    'Says what a silent machine waits for: the tasks that cannot be woken, their kernel stacks, the disk requests the host has not answered and the end of the kernel log.',
    'Exit status 0 when it could read the machine, 3 when it could not. It explains; it does not judge the machine.',
    recorded('explain-stuck', 30)],
  ['A machine that answers nothing', 'log',
    "The kernel's log, read from its ring buffer in memory. Nothing in the machine has to run.",
    'Timestamps are the kernel clock, in seconds after its boot.', recorded('log-stuck')],
  ['A machine that answers nothing', 'console',
    "What programs last wrote to the serial console, from the driver's transmit buffer: often the start program's own last words.",
    'The buffer holds the last bytes only. Colour codes are taken out; other control characters are shown, not obeyed.',
    recorded('console-stuck')],
  ['A machine that answers nothing', 'info',
    'Where the kernel of a machine stands, what it is, and what reading it cost.', '',
    recorded('info-stuck')],
  ['A machine that answers nothing', 'crash',
    'Says why a kernel died: what it said, the process it was serving and its parents, the instruction it stopped at with each register named, the trace, and who held the memory at that moment.',
    'Exit status 1 when the kernel panicked or faulted. `--report FILE` explains a fault saved from a console against this machine\'s memory. Instructions are shown where the kernel reported a faulting one; a panic the kernel called itself has none.',
    recorded('oom', 34)],
  ['What runs inside', 'ps',
    'The processes, found four ways: task list, PID index, slabs and run queues. A living process that one of the first two does not hold is marked HIDDEN.',
    'NSPID is the number as the process counts itself inside its container. Exit status 0: it lists; `hidden` judges.',
    some('ps-hidden', /^\$|^PID|^6[2-9] |^7\d /)],
  ['What runs inside', 'proc',
    'One process: identity, namespaces, open files and sockets, mapped memory and kernel stack.', '',
    recorded('proc', 28)],
  ['What runs inside', 'lsmod',
    'The modules by four views and an account of executable memory: every page mapped as code should have an owner.',
    'Code inside a BPF JIT pack is counted, not reported as unowned.', recorded('lsmod')],
  ['What runs inside', 'bpf', 'The BPF programs loaded in a machine, with the id and tag the kernel gave them.', '',
    recorded('bpf')],
  ['What runs inside', 'hidden',
    'Processes and modules missing from the lists they should be on, and code nobody owns.',
    'Exit status 1 when there is a finding, 0 when there is none, 3 when it could not look. The example is a copy of a machine\'s memory in which one process was taken out of its lists with `cargo run -p ug-objects --example hide_in_copy`.',
    recorded('hidden')],
  ['Where the memory went', 'memory',
    'Says whose every page of a machine is: each process\'s heap, stack and libraries, each cached file by its path, each kernel cache by name. On a running fork it counts the pages the fork holds of its own: what it costs its host beyond the point it came from.',
    'Memory that is free inside the guest but held by the host, and file cache that could be dropped, are said first. `--all` counts every page of a running machine; `--map FILE` writes the owner of every frame.',
    recorded('memory', 34)],
  ['Where the memory went', 'diff',
    'Says what happened between two states of a machine: which pages changed and whose they are now and were before, which programs started and ended, which ports opened, which files came and went, and what the kernel said.',
    'The first state is a dump; the second a dump or the running machine.', recorded('diff', 34)],
  ['Where the memory went', 'odd',
    'Names the one machine of a fleet that is not like the others, and in what: a program, a listening port, a connection, a module, a BPF program or a file only it has.',
    'Takes three machines or more; `--all` takes every machine of the worker. Exit status 1 when one differs. It compares what machines do, and says nothing about whether that is wrong.',
    recorded('odd')],
  ['Where the memory went', 'addr',
    'Says what stands at an address: a function and how far into it, a field of one process\'s structure, a byte of a cached file, a place on a kernel stack.',
    'Takes `0x…`, `phys:0x…`, a symbol or `symbol+0x10`; `--words N` names what the next words point to.', recorded('addr')],
  ['The worker', 'daemon',
    'Follows every machine of the worker, scans what is new or has written much, and tells each finding and notice once.',
    'Started by the service that `install` puts in place. It locks itself down before it reads the first machine.', null],
  ['The worker', 'top', 'The fleet as the daemon sees it: family, source, pages written, last scan, findings.', '',
    some('daemon', /^underglass 0|^checks:|^MACHINE|^(└ )?mch_/)],
  ['The worker', 'scan',
    'Looks now, at the machines named or at all of them, or at memory dumps.',
    'Exit status 0 nothing found, 1 a finding, 4 nothing found but not everything could be checked. So `scan "$M" && vx machine capture "$M"` captures only a machine with nothing found.',
    recorded('scan-hidden')],
  ['The worker', 'show', 'What the daemon knows of one machine, with its open findings and notices.', '', null],
  ['The worker', 'watch',
    'The events as they happen: came, captured, found, cleared, notice, went, scan-failed, scan-recovered.',
    'Events are numbered; `--since` continues where a reader stopped. A machine that is still booting can fail one scan and recover.',
    recorded('events')],
  ['The worker', 'quarantine',
    'Prints the `vx` commands that put a machine aside in an order that keeps the evidence. None of them is run: Underglass holds no key to the API.',
    '', some('quarantine', /^vx /)],
  ['The worker', 'metrics', 'The daemon\'s numbers in the Prometheus text format.',
    'The daemon opens no network port; `[metrics] file` writes the same text for a textfile collector.',
    recorded('metrics')],
  ['The worker', 'list', 'Every machine on the worker, straight from the host module, with what its kernel says it is. No daemon needed.', 'Needs root.', null],
  ['Dumps and profiles', 'dump',
    'A machine\'s memory into a sparse flat file that the other commands read on any computer.',
    'The file holds whatever secrets the machine holds. It is made readable by its owner only; delete it when done.', null],
  ['Dumps and profiles', 'cost',
    'What reading these forks of one point costs when their shared parent is read once, and a check that no page differs where a fork never wrote.',
    '', null],
  ['Dumps and profiles', 'profile',
    'The kernel profiles: symbols and structure layouts of one exact guest kernel. `show` lists them, `make` builds one from a kernel image, its BTF and its configuration.',
    'One profile is built in: virtax\'s guest kernel 6.18.66 on x86-64.', null],
  ['Setup', 'install', 'Puts the programs, the service, the configuration, completions and manual pages in place and starts the service.',
    'It writes down the hash of every file it wrote, and overwrites nothing somebody else put there without `--force`.', null],
  ['Setup', 'uninstall', 'Takes away what `install` wrote, and nothing else.', '`--purge` also removes the configuration and what the daemon remembers.', null],
  ['Setup', 'config', 'Checks a configuration file, shows the settings in force, or prints the default file with every setting explained.', '', null],
  ['Setup', 'sandbox', 'Locks its own process down as the daemon does and then tries what must not work.', 'Run it on a new kernel before trusting the lock-down there.', some('daemon', /^HOLDS|lock-down holds on/)],
  ['Setup', 'completions', 'The script that teaches a shell to complete `underglass`.', '', null],
  ['Setup', 'man', 'The manual page, or one for every command into a folder.', '', null],
];

const companions = new Set([
  'ps', 'proc', 'lsmod', 'bpf', 'hidden', 'explain', 'memory', 'diff', 'odd', 'addr', 'crash',
]);
const GLOBALS = /^\s+(--profile|--json|--config|--socket|-h,|-V,)/;

function help(name) {
  const [program, args] = companions.has(name)
    ? [`underglass-${name}`, ['--help']]
    : ['underglass', [name, '--help']];
  const text = execFileSync(join(built, program), args, {
    encoding: 'utf8',
    env: { PATH: process.env.PATH, COLUMNS: '100' },
  });
  const kept = [];
  let skipping = false;
  for (const line of text.replace(`underglass-${name}`, `underglass ${name}`).split('\n')) {
    // An option every command takes is described once, in the index.
    if (GLOBALS.test(line)) skipping = true;
    else if (/^\s+-/.test(line) || !line.startsWith(' ')) skipping = false;
    if (!skipping) kept.push(line.trimEnd());
  }
  return kept.join('\n').replace(/\n(Arguments|Options):\n(?=\n|$)/g, '\n').trimEnd();
}

mkdirSync(pages, { recursive: true });
const index = [
  '# Commands',
  '',
  '`underglass NAME`, one page each. A `TARGET` is a running machine (`mch_…`, needs root on its worker) or a memory dump (a file, on any computer).',
  '',
  'Options every command takes: `--json`, and `--profile FILE` for a kernel profile. `--config FILE` and `--socket PATH` belong to the commands that speak to the daemon.',
  '',
  '| Exit status | Means |',
  '|---|---|',
  '| 0 | done, nothing found |',
  '| 1 | at least one finding |',
  '| 2 | the command line is wrong |',
  '| 3 | the command could not do its work |',
  '| 4 | nothing found, but not everything could be checked |',
];
let group = '';
for (const [section, name, purpose, know, example] of COMMANDS) {
  if (section !== group) {
    group = section;
    index.push('', `## ${group}`, '', '| Command | What it does |', '|---|---|');
  }
  index.push(`| [\`${name}\`](${name}.md) | ${purpose.split(/(?<=\.) /)[0]} |`);
  const page = [`# underglass ${name}`, '', purpose, ''];
  if (know) page.push(know, '');
  page.push('```text', help(name), '```', '');
  if (example) {
    page.push('## Recorded', '', '```text', example.text, '```', '', `From ${example.source}`, '');
  }
  page.push('[All commands](README.md)', '');
  writeFileSync(join(pages, `${name}.md`), page.join('\n'));
}
writeFileSync(join(pages, 'README.md'), `${index.join('\n')}\n`);
console.log(`${COMMANDS.length} pages in docs/commands`);
