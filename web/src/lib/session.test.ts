import { describe, expect, it } from 'vitest';
import { Api } from './api';
import { MemoryStore } from './persist';
import { NEWER_COPY, OPEN_FAILED, Session } from './session.svelte';
import { fakeServer, hlc } from './test/fake-server';

function memoryStorage() {
  const m = new Map<string, string>();
  return {
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
    m,
  };
}

function setup() {
  const server = fakeServer();
  const storage = memoryStorage();
  const store = new MemoryStore();
  const went: (string | null)[] = [];
  const session = new Session({
    storage,
    store,
    api: new Api('', server.fetch),
    openStream: null,
    navigate: (url) => went.push(url),
  });
  return { server, storage, store, session, went };
}

const settle = () => new Promise((r) => setTimeout(r, 20));

describe('Session', () => {
  it('names each tab under a lasting name for the browser', () => {
    const { storage, session } = setup();
    const other = new Session({ storage, store: new MemoryStore(), navigate: () => {} });
    const device = storage.m.get('slate.client')!;
    expect(device).toMatch(/^web-[a-z0-9]{8}$/);
    expect(session.replica.clientId).toMatch(new RegExp(`^${device}-[a-z0-9]{4}$`));
    expect(other.replica.clientId.startsWith(`${device}-`)).toBe(true);
    expect(other.replica.clientId).not.toBe(session.replica.clientId);
  });

  it("sends a closed tab's leftover changes under that tab's name", async () => {
    const { server, storage, store, session } = setup();
    await session.open();
    await settle();
    session.sync.stop();
    server.status = 503;
    session.replica.edit('task', 'x', { space_id: 'space-work', title: 'From the old tab' });
    await session.sync.cycle();
    expect(store.outbox.size).toBe(2);

    server.status = null;
    const next = new Session({ storage, store, api: new Api('', server.fetch), openStream: null, navigate: () => {} });
    next.replica.onLocalEdit = null;
    await next.open();
    next.replica.edit('task', 'y', { space_id: 'space-work', title: 'From the new tab' });
    await next.sync.cycle();
    next.sync.stop();
    expect(next.unsynced).toBe(0);
    const titles = server.log.filter((c) => c.field === 'title');
    expect(titles.map((c) => c.id).sort()).toEqual(['x', 'y']);
    expect(titles.find((c) => c.id === 'x')!.hlc.endsWith(session.replica.clientId)).toBe(true);
    expect(titles.find((c) => c.id === 'y')!.hlc.endsWith(next.replica.clientId)).toBe(true);
  });

  it('starts a new account with no spaces; he makes his own', async () => {
    const { server, session } = setup();
    await session.open();
    await settle();
    expect(session.replica.spaces.size).toBe(0);
    expect(server.log.filter((c) => c.entity === 'space')).toEqual([]);
    session.sync.stop();
  });

  it('leaves existing spaces alone', async () => {
    const { server, session } = setup();
    server.add({ entity: 'space', id: 'mine', field: 'key', value: 'HOME', hlc: hlc(1000) });
    await session.open();
    await settle();
    expect([...session.replica.spaces.keys()]).toEqual(['mine']);
    session.sync.stop();
  });

  it('wipes the device copy when the login service stops knowing the browser', async () => {
    const { server, storage, store, session, went } = setup();
    server.add({ entity: 'space', id: 'mine', field: 'key', value: 'HOME', hlc: hlc(1000) });
    await session.open();
    await session.replica.flush();
    expect(store.rows.size).toBe(1);

    server.status = 401;
    await session.sync.cycle();
    await settle();
    expect(store.rows.size).toBe(0);
    expect(storage.m.has('slate.client')).toBe(false);
    expect(went).toEqual([null]);
  });

  it('keeps unsynced changes when the login service stops knowing the browser, and sends them after', async () => {
    const { server, storage, store, session, went } = setup();
    server.add({ entity: 'space', id: 'mine', field: 'key', value: 'HOME', hlc: hlc(1000) });
    await session.open();
    await settle();
    server.status = 401;
    session.replica.edit('task', 'x', { space_id: 'mine', title: 'Written offline' });
    await session.sync.cycle();
    await settle();
    expect(went).toEqual([null]);
    expect(store.rows.size).toBe(0);
    expect(store.outbox.size).toBe(2);
    const id = storage.m.get('slate.client');
    expect(session.replica.clientId.startsWith(`${id}-`)).toBe(true);

    // Signed in again: the same device picks up where it was.
    server.status = null;
    const again = new Session({ storage, store, api: new Api('', server.fetch), openStream: null, navigate: () => {} });
    expect(again.replica.clientId.startsWith(`${id}-`)).toBe(true);
    await again.open();
    await settle();
    expect(server.log.some((c) => c.id === 'x' && c.field === 'title')).toBe(true);
    expect(again.unsynced).toBe(0);
    again.sync.stop();
  });

  it("wipes, then goes to the server's sign-out page on sign-out", async () => {
    const { store, session, went } = setup();
    await session.open();
    await session.replica.flush();
    await session.signOut();
    expect(store.rows.size).toBe(0);
    expect(store.outbox.size).toBe(0);
    expect(went).toEqual(['https://login.example.test/logout']);
  });

  it('sends waiting changes before it signs out', async () => {
    const { server, session, went } = setup();
    await session.open();
    await settle();
    session.sync.stop();
    session.replica.edit('task', 'x', { space_id: 'space-work', title: 'Last thing' });
    expect(session.unsynced).toBe(2);
    await session.signOut();
    expect(server.log.some((c) => c.id === 'x' && c.field === 'title')).toBe(true);
    expect(went).toEqual(['https://login.example.test/logout']);
  });

  it('has no sign-out page when the server names none, and reloads after the wipe', async () => {
    const { server, storage, store, session, went } = setup();
    server.signOutUrl = null;
    await session.open();
    expect(session.signOutUrl).toBeNull();
    expect(storage.m.has('slate.signOutUrl')).toBe(false);
    await session.signOut();
    expect(store.rows.size).toBe(0);
    expect(went).toEqual([null]);
  });

  it('asks the server for an old short id of a task that moved', async () => {
    const { server, session } = setup();
    await session.open();
    await settle();
    session.replica.edit('task', 'moved', { space_id: 'space-work', title: 'Moved' });
    server.formerIds.set('PER-3', 'moved');
    expect(await session.findTask('per-3')).toBe('moved');
    expect(await session.findTask('PER-9')).toBeNull();
    session.replica.edit('task', 'moved', { deleted: true });
    expect(await session.findTask('PER-3')).toBeNull();
    server.status = 503;
    expect(await session.findTask('PER-3')).toBeNull();
  });

  it('remembers the sign-out page for when the server is out of reach', async () => {
    const { server, storage, store } = setup();
    const open = async () => {
      const s = new Session({ storage, store, api: new Api('', server.fetch), openStream: null, navigate: () => {} });
      await s.open();
      s.sync.stop();
      return s;
    };
    await open();
    expect(storage.m.get('slate.signOutUrl')).toBe('https://login.example.test/logout');

    server.status = 503;
    expect((await open()).signOutUrl).toBe('https://login.example.test/logout');

    server.status = null;
    server.signOutUrl = null;
    expect((await open()).signOutUrl).toBeNull();
    expect(storage.m.has('slate.signOutUrl')).toBe(false);
  });

  it('keeps the device copy while changes are still waiting', async () => {
    const { server, storage, session, went } = setup();
    await session.open();
    await settle();
    server.status = 503;
    session.replica.edit('task', 'x', { space_id: 'space-work', title: 'Offline thing' });
    await session.sync.cycle();
    expect(await session.setOnlineOnly(true)).toBe(false);
    expect(storage.m.has('slate.onlineOnly')).toBe(false);
    expect(session.unsynced).toBe(2);
    expect(went).toEqual([]);
    session.sync.stop();
  });

  it('sends waiting changes, then turns the device copy off', async () => {
    const { server, storage, session, went } = setup();
    await session.open();
    await settle();
    session.sync.stop();
    session.replica.edit('task', 'x', { space_id: 'space-work', title: 'Last thing' });
    session.sync.connection = 'online';
    expect(await session.setOnlineOnly(true)).toBe(true);
    expect(server.log.some((c) => c.id === 'x' && c.field === 'title')).toBe(true);
    expect(storage.m.get('slate.onlineOnly')).toBe('1');
    expect(went).toEqual([null]);
  });

  it("says to reload when the device copy won't open, and doesn't sync", async () => {
    const store = new MemoryStore();
    store.load = () => Promise.reject(new DOMException('newer', 'VersionError'));
    const { server, storage } = setup();
    const session = new Session({ storage, store, api: new Api('', server.fetch), openStream: null, navigate: () => {} });
    await session.open();
    expect(session.loaded).toBe(false);
    expect(session.reload).toBe(NEWER_COPY);
    expect(session.sync.connection).toBe('stopped');
    expect(server.requests).toEqual([]);

    store.load = () => Promise.reject(new Error('disk'));
    const other = new Session({ storage, store, api: new Api('', server.fetch), openStream: null, navigate: () => {} });
    await other.open();
    expect(other.reload).toBe(OPEN_FAILED);
  });

  it("says to reload when the device copy opens but can't be read", async () => {
    const store = new MemoryStore();
    store.load = async () => ({ rows: null as never, outbox: [], agentEdits: [], meta: new Map() });
    const { server, storage } = setup();
    const session = new Session({ storage, store, api: new Api('', server.fetch), openStream: null, navigate: () => {} });
    await expect(session.open()).resolves.toBeUndefined();
    expect(session.loaded).toBe(false);
    expect(session.reload).toBe(OPEN_FAILED);
    expect(session.sync.connection).toBe('stopped');
    expect(server.requests).toEqual([]);
  });
});
