// slate's service worker: keeps the app's own files so it opens with no
// connection. It never touches /api; tasks live in IndexedDB and sync
// handles them. Pages come from the network first, so a signed-out
// browser is still sent to the login service, and the kept copy is only
// used when the server can't be reached.

const CACHE = 'slate-app';
const SHELL = '/';

self.addEventListener('install', (event) => {
  event.waitUntil(
    keepShell()
      .catch(() => {})
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('fetch', (event) => {
  const req = event.request;
  const url = new URL(req.url);
  if (req.method !== 'GET' || url.origin !== self.location.origin) return;
  if (url.pathname.startsWith('/api/') || url.pathname === '/healthz') return;
  if (req.mode === 'navigate') event.respondWith(page(req, event));
  else if (url.pathname.startsWith('/assets/')) event.respondWith(asset(req));
  else event.respondWith(other(req));
});

/** A response from slate itself, not an error or a sign-in redirect. */
function usable(res) {
  return res.ok && res.type === 'basic' && !res.redirected;
}

/** The app page: the network's when it answers, the kept one when it can't. */
async function page(req, event) {
  try {
    const res = await fetch(req);
    if (res.status < 500) {
      if (usable(res)) event.waitUntil(keepShell(res.clone()).catch(() => {}));
      return res;
    }
  } catch {
    // Offline; fall through to the kept page.
  }
  return (await caches.match(SHELL)) ?? Response.error();
}

/** Built files have a hash in their name, so a kept one is never stale. */
async function asset(req) {
  const kept = await caches.match(req);
  if (kept) return kept;
  const res = await fetch(req);
  if (usable(res)) {
    const cache = await caches.open(CACHE);
    await cache.put(req, res.clone());
  }
  return res;
}

/** Icons and the manifest: fresh when online, kept for offline. */
async function other(req) {
  try {
    const res = await fetch(req);
    if (usable(res)) {
      const cache = await caches.open(CACHE);
      await cache.put(req, res.clone());
    }
    return res;
  } catch {
    return (await caches.match(req)) ?? Response.error();
  }
}

/**
 * Keeps the app page and the built files it names, and drops files an
 * older build used.
 */
async function keepShell(res) {
  const page = res ?? (await fetch(SHELL, { cache: 'no-cache', redirect: 'manual' }));
  if (!usable(page) || !(page.headers.get('content-type') ?? '').includes('text/html')) return;
  const html = await page.clone().text();
  const files = [...html.matchAll(/(?:src|href)="(\/assets\/[^"]+)"/g)].map((m) => m[1]);
  const cache = await caches.open(CACHE);
  const same = (await (await cache.match(SHELL))?.text()) === html;
  await cache.put(SHELL, page);
  for (const file of files) {
    if (!(await cache.match(file))) await cache.add(file);
  }
  // The same build's other files are ones it loads when they're needed.
  if (same) return;
  for (const req of await cache.keys()) {
    const path = new URL(req.url).pathname;
    if (path.startsWith('/assets/') && !files.includes(path)) await cache.delete(req);
  }
}
