import { describe, expect, it, vi } from 'vitest';
import { Api } from './api';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { Sync } from './sync.svelte';
import { msOf } from './hlc';
import { fakeServer, hlc } from './test/fake-server';

function setup() {
  const server = fakeServer();
  const store = new MemoryStore();
  const replica = new Replica(store, 'web-test0001');
  const problems: string[] = [];
  let signedOut = 0;
  const sync = new Sync(
    replica,
    new Api('', server.fetch),
    { signedOut: () => signedOut++, problem: (m) => problems.push(m), outdated: () => {} },
    null,
  );
  // Tests run cycles themselves.
  replica.onLocalEdit = null;
  return { server, store, replica, sync, problems, signedOut: () => signedOut };
}

describe('Sync', () => {
  it('splits a push that would be too big into smaller ones', async () => {
    const { server, replica, sync } = setup();
    const long = 'x'.repeat(300_000);
    for (let i = 0; i < 5; i++) replica.edit('task', `i${i}`, { description: long });
    await sync.cycle();
    expect(replica.outbox).toHaveLength(0);
    expect(server.pushes).toEqual([3, 2]);
  });

  it('sends less at a time when something on the way says too big', async () => {
    const { server, replica, sync, problems } = setup();
    server.maxBody = 700_000;
    const long = 'x'.repeat(200_000);
    for (let i = 0; i < 4; i++) replica.edit('task', `i${i}`, { description: long });
    await sync.cycle();
    expect(replica.outbox).toHaveLength(0);
    expect(server.pushes).toEqual([2, 2]);
    expect(problems).toEqual([]);
    expect(sync.connection).toBe('online');
  });

  it('drops one change too big to ever save, and sends the rest', async () => {
    const { server, replica, sync, problems } = setup();
    server.add({ entity: 'task', id: 'i1', field: 'description', value: 'kept', hlc: hlc(1000) });
    await sync.cycle();
    server.maxBody = 300_000;
    replica.edit('task', 'i1', { description: 'x'.repeat(400_000) });
    replica.edit('task', 'i1', { title: 'renamed' });
    await sync.cycle();

    expect(replica.outbox).toHaveLength(0);
    expect(replica.tasks.get('i1')!.description).toBe('kept');
    expect(replica.tasks.get('i1')!.title).toBe('renamed');
    expect(problems).toEqual(["slate didn't save a change: it was too big to save"]);
    expect(sync.connection).toBe('online');
  });

  it('pushes local edits, then pulls everything else', async () => {
    const { server, replica, sync } = setup();
    server.add({ entity: 'space', id: 'w', field: 'name', value: 'Work', hlc: hlc(1000) });
    replica.edit('space', 'p', { name: 'Personal' });
    await sync.cycle();

    expect(replica.outbox).toHaveLength(0);
    expect(server.log.map((c) => c.id)).toEqual(['w', 'p']);
    expect(replica.spaces.get('w')!.name).toBe('Work');
    expect(replica.cursor).toBe(2);
    expect(sync.connection).toBe('online');
  });

  it('keeps the saved cursor below rows of a kind this app does not know yet', async () => {
    const { server, replica, sync } = setup();
    server.add({ entity: 'task', id: 'i1', field: 'title', value: 'a', hlc: hlc(1000) });
    server.add({ entity: 'gizmo' as never, id: 'g', field: 'name', value: 'new', hlc: hlc(1001) });
    server.add({ entity: 'task', id: 'i2', field: 'title', value: 'b', hlc: hlc(1002) });
    await sync.cycle();
    expect(replica.tasks.size).toBe(2);
    expect(replica.cursor).toBe(3);
    const saved = async () => (await replica.store.load()).meta.get('cursor');
    expect(await saved()).toBe(1);
    server.add({ entity: 'task', id: 'i3', field: 'title', value: 'c', hlc: hlc(1003) });
    await sync.cycle();
    expect(replica.cursor).toBe(4);
    expect(await saved()).toBe(1);

    // Opened again, it pulls from there; rows it has are skipped by their clocks.
    const again = new Replica(replica.store, 'web-test0002');
    again.load(await replica.store.load());
    expect(again.cursor).toBe(1);
    expect(again.tasks.size).toBe(3);
  });

  it('pulls page after page', async () => {
    const { server, replica, sync } = setup();
    server.pageSize = 2;
    for (let i = 0; i < 5; i++) {
      server.add({ entity: 'task', id: `i${i}`, field: 'title', value: `t${i}`, hlc: hlc(1000 + i) });
    }
    await sync.cycle();
    expect(replica.tasks.size).toBe(5);
    expect(replica.cursor).toBe(5);
  });

  it('marks agent changes after the first pull only', async () => {
    const { server, replica, sync } = setup();
    server.add({ entity: 'task', id: 'i1', field: 'title', value: 'a', hlc: hlc(1000) }, 'Nikhil', 'claude');
    await sync.cycle();
    expect(replica.agentEdits.size).toBe(0);
    server.add({ entity: 'task', id: 'i1', field: 'title', value: 'b', hlc: hlc(2000) }, 'Nikhil', 'claude');
    await sync.cycle();
    expect(replica.agentEdits.get('task/i1/title')).toMatchObject({ agent: 'claude', prev: 'a' });
  });

  it("puts the server's value back when it refuses a change", async () => {
    const { server, replica, sync, problems } = setup();
    server.add({ entity: 'task', id: 'i1', field: 'title', value: 'kept', hlc: hlc(1000) });
    await sync.cycle();
    server.reject = (c) => (c.field === 'due' ? 'due must be a YYYY-MM-DD date or null' : null);
    replica.edit('task', 'i1', { due: 'friday' });
    replica.edit('task', 'i1', { title: 'renamed' });
    await sync.cycle();

    expect(replica.outbox).toHaveLength(0);
    expect(replica.tasks.get('i1')!.due).toBeNull();
    expect(replica.tasks.get('i1')!.title).toBe('renamed');
    expect(problems).toEqual(["slate didn't save a change: due must be a YYYY-MM-DD date or null"]);
  });

  it('puts back just the refused field, on the device too, without pulling everything again', async () => {
    const { server, store, replica, sync } = setup();
    server.add({ entity: 'task', id: 'i1', field: 'due', value: '2026-12-01', hlc: hlc(1000) });
    await sync.cycle();
    const clear = vi.spyOn(replica, 'clear');
    server.reject = (c) => (c.field === 'due' ? 'no' : null);
    replica.edit('task', 'i1', { due: '2026-12-02' });
    replica.edit('task', 'i1', { due: '2026-12-03' });
    replica.edit('task', 'i1', { title: 'kept' });
    await sync.cycle();
    await replica.flush();

    expect(clear).not.toHaveBeenCalled();
    expect(replica.tasks.get('i1')).toMatchObject({ due: '2026-12-01', title: 'kept' });
    expect(store.rows.get('task/i1')!.row).toMatchObject({ due: '2026-12-01', title: 'kept' });
    expect(store.rows.get('task/i1')!.hlc.due).toBe(hlc(1000));
  });

  it('puts back a refused status with its closed and completed times', async () => {
    const { server, replica, sync } = setup();
    server.add({ entity: 'task', id: 'i1', field: 'status', value: 'todo', hlc: hlc(1000) });
    await sync.cycle();
    server.reject = (c) => (c.field === 'status' ? 'no' : null);
    replica.edit('task', 'i1', { status: 'done' });
    expect(replica.tasks.get('i1')!.closed).not.toBeNull();
    await sync.cycle();
    expect(replica.tasks.get('i1')).toMatchObject({ status: 'todo', completed: null, closed: null });
  });

  it('takes away a row made here when the server refuses all of it', async () => {
    const { server, store, replica, sync } = setup();
    server.reject = (c) => (c.id === 'new' ? 'no' : null);
    replica.edit('label', 'new', { name: 'x', color: 'red' });
    await replica.flush();
    expect(store.rows.has('label/new')).toBe(true);
    await sync.cycle();
    await replica.flush();
    expect(replica.labels.has('new')).toBe(false);
    expect(store.rows.has('label/new')).toBe(false);
  });

  it("goes back to the server's value that came in under a refused edit", async () => {
    const { server, replica, sync } = setup();
    server.add({ entity: 'task', id: 'i1', field: 'title', value: 'one', hlc: hlc(1000) });
    await sync.cycle();
    replica.edit('task', 'i1', { title: 'mine' });
    // Another device's edit, older than mine, reaches the server first.
    server.add({ entity: 'task', id: 'i1', field: 'title', value: 'theirs', hlc: hlc(2000) });
    replica.applyRemote({ ...server.log.at(-1)!, seq: 99, author: 'Nikhil' }, false);
    expect(replica.tasks.get('i1')!.title).toBe('mine');
    server.reject = (c) => (c.field === 'title' ? 'no' : null);
    await sync.cycle();
    expect(replica.tasks.get('i1')!.title).toBe('theirs');
  });

  it('pulls everything again for a refused change an older app saved', async () => {
    const { server, replica, sync } = setup();
    server.add({ entity: 'task', id: 'i1', field: 'title', value: 'kept', hlc: hlc(1000) });
    await sync.cycle();
    replica.edit('task', 'i1', { title: 'refused' });
    delete replica.outbox[0]!.prev;
    const clear = vi.spyOn(replica, 'clear');
    server.reject = () => 'no';
    await sync.cycle();
    expect(clear).toHaveBeenCalled();
    expect(replica.tasks.get('i1')!.title).toBe('kept');
  });

  it("starts over from the server's copy after its data was restored", async () => {
    const { server, replica, sync, problems } = setup();
    server.add({ entity: 'task', id: 'i1', field: 'title', value: 'backed up', hlc: hlc(1000) });
    await sync.cycle();
    server.add({ entity: 'task', id: 'i1', field: 'title', value: 'lost', hlc: hlc(2000) });
    server.add({ entity: 'task', id: 'i2', field: 'title', value: 'also lost', hlc: hlc(2001) });
    await sync.cycle();
    expect(replica.tasks.get('i1')!.title).toBe('lost');

    server.restoreTo(1);
    server.status = 503;
    replica.edit('task', 'i3', { title: 'made offline' });
    await sync.cycle();
    server.status = null;
    await sync.cycle();

    expect(sync.connection).toBe('online');
    expect(replica.tasks.get('i1')!.title).toBe('backed up');
    expect(replica.tasks.has('i2')).toBe(false);
    // An edit that hadn't synced yet goes up after the restore.
    expect(replica.tasks.get('i3')!.title).toBe('made offline');
    expect(server.log.map((c) => c.id)).toEqual(['i1', 'i3']);
    expect(replica.cursor).toBe(1002);
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/restored from a backup/);
  });

  it('moves past the jump a server makes when it starts', async () => {
    const { server, replica, sync, problems } = setup();
    server.add({ entity: 'space', id: 'w', field: 'name', value: 'Work', hlc: hlc(1000) });
    await sync.cycle();
    server.restoreTo(1);
    await sync.cycle();
    expect(replica.cursor).toBe(1001);
    expect(replica.spaces.get('w')!.name).toBe('Work');
    expect(problems).toEqual([]);
  });

  it("stamps edits by the server's time when this device's clock is days ahead", async () => {
    const { server, replica, sync, problems } = setup();
    const day = 24 * 60 * 60 * 1000;
    server.now = Date.now() - 2 * day;
    replica.edit('task', 'i1', { title: 'made with a wrong clock' });
    await sync.cycle();

    expect(replica.outbox).toHaveLength(0);
    expect(server.log).toHaveLength(1);
    expect(server.log[0]!.value).toBe('made with a wrong clock');
    expect(Math.abs(msOf(server.log[0]!.hlc) - server.now)).toBeLessThan(1000);
    expect(replica.tasks.get('i1')!.title).toBe('made with a wrong clock');
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/clock is more than 5 minutes ahead/);

    // Later edits go by the server's time from the start, with no word.
    replica.edit('task', 'i1', { title: 'renamed' });
    await sync.cycle();
    expect(server.log.at(-1)!.value).toBe('renamed');
    expect(problems).toHaveLength(1);
  });

  it('leaves a clock that is only a little off alone', async () => {
    const { server, replica, sync } = setup();
    server.now = Date.now() - 5_000;
    await sync.cycle();
    expect(replica.clock.offset).toBe(0);
    server.now = Date.now() - 60 * 60 * 1000;
    await sync.cycle();
    expect(replica.clock.offset).toBeLessThan(-59 * 60 * 1000);
  });

  it('says so when a web page answers instead of slate', async () => {
    const replica = new Replica(new MemoryStore(), 'web-test0001');
    const problems: string[] = [];
    const page = async () =>
      new Response('<html>Sign in to the Wi-Fi</html>', { headers: { 'content-type': 'text/html' } });
    const hooks = { signedOut: () => {}, problem: (m: string) => problems.push(m), outdated: () => {} };
    const sync = new Sync(replica, new Api('', page as typeof fetch), hooks, null);
    replica.onLocalEdit = null;
    replica.edit('space', 'w', { name: 'Work' });
    await sync.cycle();
    sync.stop();
    expect(sync.connection).toBe('offline');
    expect(replica.outbox).toHaveLength(1);
    expect(problems).toEqual(["slate refused to sync: the answer was a web page, not slate's data"]);
  });

  it('keeps edits made while offline and sends them later', async () => {
    const { server, replica, sync } = setup();
    server.status = 503;
    replica.edit('space', 'w', { name: 'Work' });
    await sync.cycle();
    expect(sync.connection).toBe('offline');
    expect(replica.outbox).toHaveLength(1);

    server.status = null;
    await sync.cycle();
    expect(sync.connection).toBe('online');
    expect(replica.outbox).toHaveLength(0);
    sync.stop();
  });

  it.each([401, 302])('treats a %i from the login proxy as signed out', async (status) => {
    const { server, sync, signedOut } = setup();
    server.status = status;
    await sync.cycle();
    expect(sync.connection).toBe('signed-out');
    expect(signedOut()).toBe(1);
    sync.request();
    expect(server.requests).toHaveLength(1);
  });
});
