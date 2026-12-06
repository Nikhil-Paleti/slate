// The service worker that lets slate open with no connection. It keeps
// only the app's own files; issues stay in IndexedDB. Online-only mode,
// sign-out and a revoked session remove it along with everything else.

const SW = '/sw.js';

/** Turns the offline app on, or off in online-only mode. */
export async function setUpOffline(onlineOnly: boolean): Promise<void> {
  if (typeof navigator === 'undefined' || !('serviceWorker' in navigator)) return;
  if (onlineOnly) await forgetOffline();
  else await navigator.serviceWorker.register(SW);
}

/** Removes the service worker and the files it kept. */
export async function forgetOffline(): Promise<void> {
  if (typeof navigator !== 'undefined' && 'serviceWorker' in navigator) {
    for (const r of await navigator.serviceWorker.getRegistrations()) await r.unregister();
  }
  if (typeof caches !== 'undefined') {
    for (const key of await caches.keys()) await caches.delete(key);
  }
}
