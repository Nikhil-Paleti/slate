// @vitest-environment happy-dom
import { describe, expect, it, vi } from 'vitest';
import { HttpError, SignedOut } from './api';
import { fileApi, type FileApi } from './file-api';
import { pictureText } from './markdown';
import { MemoryFiles, Pictures, type KeptFile } from './pictures.svelte';

const png = (name = 'gate.png', size = 4) => new File([new Uint8Array(size)], name, { type: 'image/png' });

function server() {
  const has = new Map<string, Blob>();
  const api = {
    has,
    fail: null as unknown,
    send: vi.fn(async (id: string, _name: string, blob: Blob) => {
      if (api.fail) throw api.fail;
      has.set(id, blob);
    }),
    get: vi.fn(async (id: string) => {
      if (api.fail) throw api.fail;
      return has.get(id) ?? null;
    }),
  };
  return api satisfies FileApi;
}

describe('pictures', () => {
  it('sends a picture once a saved text shows it', async () => {
    const api = server();
    const store = new MemoryFiles();
    const p = new Pictures(store, api);
    const id = p.add(png());
    expect(p.shown.get(id)?.state).toBe('here');
    await p.send();
    expect(api.send).not.toHaveBeenCalled();
    expect(await p.saved('no picture')).toBe(false);
    expect(await p.saved(pictureText(id, 'Gate'))).toBe(true);
    expect(await p.waiting()).toBe(1);
    await Promise.all([p.send(), p.send()]);
    expect(api.send).toHaveBeenCalledTimes(1);
    expect(api.send.mock.calls[0]!.slice(0, 2)).toEqual([id, 'gate.png']);
    expect(store.files.get(id)!.state).toBe('sent');
    expect(await p.waiting()).toBe(0);
  });

  it('keeps what it could not send, over a reload too', async () => {
    const api = server();
    const store = new MemoryFiles();
    const p = new Pictures(store, api);
    const id = p.add(png());
    await p.saved(pictureText(id, ''));
    for (const e of [new TypeError('offline'), new HttpError(503, 'busy'), new HttpError(404, 'old server')]) {
      api.fail = e;
      await p.send();
      expect(await p.waiting()).toBe(1);
    }
    api.fail = new SignedOut();
    await expect(p.send()).rejects.toBeInstanceOf(SignedOut);
    api.fail = null;
    const again = new Pictures(store, api);
    again.want(id);
    await vi.waitFor(() => expect(again.shown.get(id)).toMatchObject({ state: 'here', note: 'Not sent to slate yet' }));
    await again.send();
    expect(api.has.has(id)).toBe(true);
    expect(again.shown.get(id)).not.toHaveProperty('note');
  });

  it('says so when slate will not take one, and goes on with the rest', async () => {
    const api = server();
    const problem = vi.fn();
    const p = new Pictures(new MemoryFiles(), api, problem);
    const [bad, good] = [p.add(png()), p.add(png())];
    await p.saved(pictureText(bad, '') + pictureText(good, ''));
    api.send.mockRejectedValueOnce(new HttpError(413, 'It is over 5 MB.'));
    await p.send();
    expect(problem).toHaveBeenCalledWith(expect.stringContaining('It is over 5 MB.'));
    expect(p.shown.get(bad)).toMatchObject({ state: 'here', note: 'Only on this device: It is over 5 MB.' });
    expect([...api.has.keys()]).toEqual([good]);
  });

  it('takes only pictures, up to his limit', () => {
    const p = new Pictures(new MemoryFiles(), server());
    expect(() => p.add(new File(['<svg/>'], 'a.svg', { type: 'image/svg+xml' }))).toThrow('slate takes PNG');
    expect(() => p.add(png('big.png', 1024 * 1024 + 1), 1)).toThrow('over 1 MB');
    p.add(png('fits.png', 1024 * 1024), 1);
  });

  it('fetches a picture once and looks again for one that was not there', async () => {
    const api = server();
    const store = new MemoryFiles();
    const p = new Pictures(store, api);
    p.want('x');
    p.want('x');
    await vi.waitFor(() => expect(p.shown.get('x')).toEqual({ state: 'missing' }));
    expect(api.get).toHaveBeenCalledTimes(1);
    api.fail = new TypeError('offline');
    p.lookAgain();
    await vi.waitFor(() => expect(p.shown.get('x')).toEqual({ state: 'away' }));
    api.fail = null;
    api.has.set('x', png());
    p.lookAgain();
    await vi.waitFor(() => expect(p.shown.get('x')?.state).toBe('here'));
    const calls = api.get.mock.calls.length;
    p.lookAgain();
    const next = new Pictures(store, api);
    next.want('x');
    await vi.waitFor(() => expect(next.shown.get('x')?.state).toBe('here'));
    expect(api.get).toHaveBeenCalledTimes(calls);
  });

  it('makes room by dropping what the server also has, oldest first', async () => {
    const store = new MemoryFiles();
    const kept = (id: string, state: KeptFile['state'], seen_at: number): KeptFile => ({ id, state, seen_at, blob: png(), name: '' });
    for (const f of [kept('new', 'sent', 3), kept('old', 'sent', 1), kept('mine', 'waiting', 0)]) store.files.set(f.id, f);
    const put = store.putFile;
    store.putFile = async (f) => {
      if (store.files.size >= 3 && !store.files.has(f.id)) throw new DOMException('full', 'QuotaExceededError');
      await put(f);
    };
    const api = server();
    const problem = vi.fn();
    const p = new Pictures(store, api, problem);
    const id = p.add(png());
    await p.saved('');
    expect([...store.files.keys()].sort()).toEqual(['mine', 'new', id].sort());
    store.putFile = async () => {
      throw new DOMException('full', 'QuotaExceededError');
    };
    // With no room at all it still goes to slate, from this page.
    const last = p.add(png());
    await p.saved(pictureText(last, ''));
    expect(problem).toHaveBeenCalledWith(expect.stringContaining('no room left'));
    expect(store.files.has('mine')).toBe(true);
    await p.send();
    expect(api.has.has(last)).toBe(true);
  });

  it('forgets a draft no text ever showed', async () => {
    const store = new MemoryFiles();
    store.files.set('d', { id: 'd', state: 'draft', seen_at: Date.now() - 25 * 3600_000, blob: png(), name: '' });
    await new Pictures(store, server()).waiting();
    expect(store.files.size).toBe(0);
  });
});

describe('the file calls', () => {
  const answer = (res: Response) => fileApi((async () => res) as typeof fetch);

  it('sends the bytes under the id and name', async () => {
    const fetcher = vi.fn(async (..._: Parameters<typeof fetch>) => Response.json({}, { status: 201 }));
    const file = png('a & b.png');
    await fileApi(fetcher).send('0198-a', file.name, file);
    expect(fetcher.mock.calls[0]![0]).toBe('/api/v2/files?id=0198-a&name=a+%26+b.png');
    expect(fetcher.mock.calls[0]![1]).toMatchObject({ method: 'POST', body: file });
  });

  it('tells a sign-in, a refusal and a stray web page apart', async () => {
    await expect(answer(new Response(null, { status: 302 })).get('a')).rejects.toBeInstanceOf(SignedOut);
    await expect(answer(new Response(null, { status: 401 })).send('a', '', png())).rejects.toBeInstanceOf(SignedOut);
    const large = Response.json({ error: { code: 'too_large', message: 'Too large.' } }, { status: 413 });
    await expect(answer(large).send('a', '', png())).rejects.toThrow('Too large.');
    const page = () => new Response('<html>', { headers: { 'content-type': 'text/html' } });
    await expect(answer(page()).send('a', '', png())).rejects.toThrow('web page');
    await expect(answer(page()).get('a')).rejects.toThrow("wasn't a picture");
    expect(await answer(new Response('', { status: 404 })).get('a')).toBeNull();
    const pic = new Response(png(), { headers: { 'content-type': 'image/png' } });
    expect((await answer(pic).get('a'))!.size).toBe(4);
  });
});
