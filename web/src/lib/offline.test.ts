import { afterEach, describe, expect, it, vi } from 'vitest';
import { forgetOffline, setUpOffline } from './offline';

function fakeBrowser() {
  const registered: string[] = [];
  const unregistered: number[] = [];
  const kept = new Set(['slate-app', 'old']);
  vi.stubGlobal('navigator', {
    serviceWorker: {
      register: async (url: string) => void registered.push(url),
      getRegistrations: async () => [{ unregister: async () => void unregistered.push(1) }],
    },
  });
  vi.stubGlobal('caches', {
    keys: async () => [...kept],
    delete: async (k: string) => kept.delete(k),
  });
  return { registered, unregistered, kept };
}

afterEach(() => vi.unstubAllGlobals());

describe('offline', () => {
  it('registers the worker when the device keeps a copy', async () => {
    const b = fakeBrowser();
    await setUpOffline(false);
    expect(b.registered).toEqual(['/sw.js']);
    expect(b.kept.size).toBe(2);
  });

  it('removes the worker and its files in online-only mode and on sign-out', async () => {
    const b = fakeBrowser();
    await setUpOffline(true);
    expect(b.registered).toEqual([]);
    expect(b.unregistered).toEqual([1]);
    expect(b.kept.size).toBe(0);
    await forgetOffline();
  });

  it('does nothing where there are no service workers', async () => {
    vi.stubGlobal('navigator', {});
    await expect(setUpOffline(false)).resolves.toBeUndefined();
  });
});
