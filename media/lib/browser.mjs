// A headless Chrome driven over its own protocol, with nothing installed beside Node 22 or newer.

import { spawn } from 'node:child_process';
import { mkdtempSync, readFileSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const CHROMES = [
  process.env.CHROME,
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
];

const wait = (ms) => new Promise((done) => setTimeout(done, ms));

async function portOf(profile) {
  const file = join(profile, 'DevToolsActivePort');
  for (let tries = 0; tries < 200; tries += 1) {
    if (existsSync(file)) {
      const [port] = readFileSync(file, 'utf8').split('\n');
      if (port) return port;
    }
    await wait(100);
  }
  throw new Error('the browser did not start');
}

function connect(url) {
  const socket = new WebSocket(url);
  const pending = new Map();
  let last = 0;
  socket.onmessage = ({ data }) => {
    const message = JSON.parse(data);
    const waiting = pending.get(message.id);
    if (!waiting) return;
    pending.delete(message.id);
    if (message.error) waiting.reject(new Error(message.error.message));
    else waiting.resolve(message.result);
  };
  const send = (method, params = {}) =>
    new Promise((resolve, reject) => {
      last += 1;
      pending.set(last, { resolve, reject });
      socket.send(JSON.stringify({ id: last, method, params }));
    });
  return new Promise((resolve, reject) => {
    socket.onopen = () => resolve({ send, close: () => socket.close() });
    socket.onerror = () => reject(new Error('no connection to the browser'));
  });
}

/** Starts a browser. `page(file)` opens a local page; `close()` ends it all. */
export async function browser() {
  const program = CHROMES.find((path) => path && existsSync(path));
  if (!program) throw new Error('no Chrome found; name one in CHROME');
  const profile = mkdtempSync(join(tmpdir(), 'underglass-media-'));
  const child = spawn(
    program,
    [
      '--headless=new',
      '--remote-debugging-port=0',
      `--user-data-dir=${profile}`,
      '--hide-scrollbars',
      '--force-color-profile=srgb',
      '--allow-file-access-from-files',
      '--no-first-run',
      'about:blank',
    ],
    { stdio: 'ignore' },
  );
  const port = await portOf(profile);
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const tab = await connect(targets.find((t) => t.type === 'page').webSocketDebuggerUrl);
  await tab.send('Page.enable');

  const evaluate = async (expression) => {
    const answer = await tab.send('Runtime.evaluate', {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (answer.exceptionDetails) {
      throw new Error(answer.exceptionDetails.exception?.description ?? 'the page failed');
    }
    return answer.result.value;
  };
  const size = (width, height, scale) =>
    tab.send('Emulation.setDeviceMetricsOverride', {
      width,
      height,
      deviceScaleFactor: scale,
      mobile: false,
    });
  const open = async (file) => {
    await tab.send('Page.navigate', { url: pathToFileURL(file).href });
    for (let tries = 0; tries < 200; tries += 1) {
      if (await evaluate('document.readyState === "complete" && !!window.ready')) return;
      await wait(50);
    }
    throw new Error(`${file} did not load`);
  };
  const shot = async () => {
    const answer = await tab.send('Page.captureScreenshot', {
      format: 'png',
      optimizeForSpeed: true,
    });
    return Buffer.from(answer.data, 'base64');
  };
  const close = () => {
    tab.close();
    child.once('exit', () => {
      try {
        rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
      } catch {
        // A helper of the browser still writes there: the system clears its temporary folder.
      }
    });
    child.kill();
  };
  return { open, evaluate, size, shot, close };
}
