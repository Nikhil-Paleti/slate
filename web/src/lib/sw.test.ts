// Runs public/sw.js against a fake browser: a fake network, cache and
// event target, so its rules are checked without a real service worker.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const ORIGIN = 'https://slate.test';
const SOURCE = readFileSync(new URL('../../public/sw.js', import.meta.url), 'utf8');

interface FakeRes {
  ok: boolean;
  status: number;
  type: string;
  redirected: boolean;
  headers: Headers;
  body: string;
  clone(): FakeRes;
  text(): Promise<string>;
}

function res(body: string, opts: Partial<Pick<FakeRes, 'status' | 'type' | 'redirected'>> & { mime?: string } = {}): FakeRes {
  const status = opts.status ?? 200;
  const r: FakeRes = {
    ok: status >= 200 && status < 300,
    status,
    type: opts.type ?? 'basic',
    redirected: opts.redirected ?? false,
    headers: new Headers({ 'content-type': opts.mime ?? 'text/html' }),
    body,
    clone: () => res(body, opts),
    text: async () => body,
  };
  return r;
}

const PAGE = '<script type="module" src="/assets/index-new.js"></script><link rel="stylesheet" href="/assets/index-new.css">';

function worker() {
  const path = (r: string | { url: string }) => new URL(typeof r === 'string' ? r : r.url, ORIGIN).pathname;
  const kept = new Map<string, FakeRes>([['/assets/index-old.js', res('old', { mime: 'text/javascript' })]]);
  const net = { online: true, page: res(PAGE), seen: [] as string[] };
  const fetchFn = async (r: string | { url: string }) => {
    const p = path(r);
    net.seen.push(p);
    if (!net.online) throw new TypeError('offline');
    if (p === '/' || p.startsWith('/t/')) return net.page.clone();
    return res(`file ${p}`, { mime: 'text/javascript' });
  };
  const cache = {
    put: async (r: string | { url: string }, v: FakeRes) => void kept.set(path(r), v),
    add: async (r: string) => void kept.set(path(r), await fetchFn(r)),
    match: async (r: string | { url: string }) => kept.get(path(r)),
    keys: async () => [...kept.keys()].map((p) => ({ url: ORIGIN + p })),
    delete: async (r: { url: string }) => kept.delete(path(r)),
  };
  const caches = {
    open: async () => cache,
    match: cache.match,
    keys: async () => ['slate-app'],
    delete: async () => true,
  };
  const listeners: Record<string, (e: unknown) => void> = {};
  const self = {
    location: { origin: ORIGIN },
    addEventListener: (name: string, fn: (e: unknown) => void) => (listeners[name] = fn),
    skipWaiting: async () => {},
    clients: { claim: async () => {} },
  };
  new Function('self', 'caches', 'fetch', 'Response', SOURCE)(self, caches, fetchFn, { error: () => 'error' });

  const waits: Promise<unknown>[] = [];
  async function install() {
    listeners.install!({ waitUntil: (p: Promise<unknown>) => waits.push(p) });
    await Promise.all(waits);
  }
  async function get(url: string, mode = 'no-cors'): Promise<{ handled: boolean; res?: unknown }> {
    let answer: Promise<unknown> | undefined;
    listeners.fetch!({
      request: { url: ORIGIN + url, method: 'GET', mode },
      respondWith: (p: Promise<unknown>) => (answer = p),
      waitUntil: (p: Promise<unknown>) => waits.push(p),
    });
    if (!answer) return { handled: false };
    const r = await answer;
    await Promise.all(waits);
    return { handled: true, res: r };
  }
  return { kept, net, install, get };
}

describe('service worker', () => {
  it('keeps the page and its files on install, and drops an older build', async () => {
    const w = worker();
    await w.install();
    expect([...w.kept.keys()].sort()).toEqual(['/', '/assets/index-new.css', '/assets/index-new.js']);
  });

  it('keeps what a build loads later until there is a new one', async () => {
    const w = worker();
    await w.install();
    await w.get('/assets/katex.js');
    await w.get('/', 'navigate');
    expect(w.kept.has('/assets/katex.js')).toBe(true);
    w.net.page = res(PAGE.replaceAll('new', 'newer'));
    await w.get('/', 'navigate');
    expect([...w.kept.keys()].sort()).toEqual(['/', '/assets/index-newer.css', '/assets/index-newer.js']);
  });

  it('opens from the kept page when offline', async () => {
    const w = worker();
    await w.install();
    w.net.online = false;
    const { res: page } = await w.get('/t/WRK-4', 'navigate');
    expect((page as FakeRes).body).toBe(PAGE);
    const { res: js } = await w.get('/assets/index-new.js');
    expect((js as FakeRes).body).toBe('file /assets/index-new.js');
  });

  it('never touches the API, and never keeps a sign-in redirect', async () => {
    const w = worker();
    expect((await w.get('/api/v2/sync/pull')).handled).toBe(false);
    expect((await w.get('/api/v2/sync/stream')).handled).toBe(false);
    w.net.page = res('', { status: 0, type: 'opaqueredirect' });
    const { res: page } = await w.get('/', 'navigate');
    expect((page as FakeRes).type).toBe('opaqueredirect');
    expect(w.kept.has('/')).toBe(false);
  });
});
