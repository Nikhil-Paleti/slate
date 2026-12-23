// The upgrade to spaces and topics as a browser goes through it: edits made
// before it, offline or in a tab left open, reach the server under the new
// names, and nothing is refused or lost.

import 'fake-indexeddb/auto';
import { deleteDB, openDB, type IDBPDatabase } from 'idb';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { Api } from './api';
import { DB_NAME, IdbStore } from './persist';
import { Session } from './session.svelte';
import { fakeServer, hlc, UPDATED } from './test/fake-server';
import { oldStores } from './test/old-copy';

const NODE = 'web-abcd1234-wxyz';
const T0 = Date.now() - 3_600_000;
/** An old clock, from before the edits. */
const before = hlc(T0 - 1000);

/** What the last app left on the device: synced rows, then edits that never went out. */
async function oldCopy(): Promise<{ db: IDBPDatabase; edit: (entity: string, id: string, fields: object, made?: boolean) => Promise<void> }> {
  const db = await openDB(DB_NAME, 6, { upgrade: oldStores });
  const row = (entity: string, id: string, fields: object) =>
    db.put('rows', {
      key: `${entity}/${id}`,
      entity,
      row: { id, deleted: false, created: 1, updated: 1, ...fields },
      hlc: Object.fromEntries(Object.keys(fields).map((f) => [f, before])),
    });
  await row('space', 'per', { name: 'Personal', key: 'PER' });
  await row('interest', 'home', { name: 'Home', state: 'active' });
  await row('project', 'shed', { name: 'Shed', space_id: 'per', interest_id: 'home', status: 'active' });
  await row('task', 'gate', { title: 'Fix the gate', kind: 'task', status: 'todo', space_id: 'per', project_id: 'shed', number: 7 });
  await row('task', 'link', { title: 'A link', kind: 'note', status: 'todo', space_id: 'per', project_id: 'shed', number: 8 });
  await db.put('meta', 90, 'cursor');
  let n = T0 * 1000;
  let ms = T0;
  const edit = async (entity: string, id: string, fields: object, made = false) => {
    for (const [field, value] of Object.entries(fields)) {
      const prev = made ? { value: null, hlc: null } : { value: null, hlc: before };
      await db.put('outbox', { n: n++, entity, id, field, value, hlc: hlc(ms++, NODE), prev });
    }
  };
  return { db, edit };
}

/** The server after its own upgrade: the same rows by their new names, with the clocks they had. */
function upgradedServer() {
  const server = fakeServer();
  const row = (entity: string, id: string, fields: object) => {
    for (const [field, value] of Object.entries(fields)) server.add({ entity, id, field, value, hlc: before } as never);
  };
  row('space', 'home', { name: 'Home', state: 'active' });
  row('topic', 'shed', { name: 'Shed', space_id: 'home', status: 'active' });
  row('task', 'gate', { title: 'Fix the gate', status: 'todo', topic_id: 'shed', short_id: '7k3m9x2q', old_id: 'PER-7' });
  row('task', 'link', { title: 'A link', status: null, topic_id: 'shed', short_id: 'c0ffee11', old_id: 'PER-8' });
  return server;
}

function newApp(server: ReturnType<typeof fakeServer>) {
  const kept = new Map<string, string>();
  const storage = { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k) };
  return new Session({ storage, api: new Api('', server.fetch), store: new IdbStore(), openStream: null, navigate: () => {} });
}

/** What the server took from this device, as `entity/id/field` and its value. */
const taken = (server: ReturnType<typeof fakeServer>) =>
  Object.fromEntries(server.log.filter((c) => c.hlc.endsWith(NODE)).map((c) => [`${c.entity}/${c.id}/${c.field}`, c.value]));

beforeEach(() => deleteDB(DB_NAME));

describe('the upgrade to spaces and topics', () => {
  it('sends what was done offline before it, by the new names', async () => {
    const { db, edit } = await oldCopy();
    await edit('interest', 'garden', { name: 'Garden', state: 'active', budget: { per: 60 } }, true);
    await edit('project', 'beds', { space_id: 'per', name: 'Raised beds', interest_id: 'garden', status: 'active' }, true);
    await edit('task', 'soil', { space_id: 'per', kind: 'task', project_id: 'beds', title: 'Order soil', status: 'todo' }, true);
    await edit('task', 'idea', { space_id: 'per', kind: 'note', project_id: 'beds', title: 'Seed list', status: 'todo' }, true);
    await edit('areaitem', 'area_1', { interest_id: 'garden', project_id: 'shed' }, true);
    await edit('task', 'gate', { status: 'done', space_id: 'per' });
    await edit('task', 'link', { kind: 'task' });
    await edit('timeentry', 'e1', { task_id: 'gate', note: '', deleted: false, started_at: T0 }, true);
    db.close();

    const server = upgradedServer();
    const session = newApp(server);
    await session.open();

    expect([session.unsynced, session.problems, session.reload]).toEqual([0, [], null]);
    expect(taken(server)).toEqual({
      'space/garden/name': 'Garden',
      'space/garden/state': 'active',
      'topic/beds/name': 'Raised beds',
      'topic/beds/space_id': 'garden',
      'topic/beds/status': 'active',
      'task/soil/topic_id': 'beds',
      'task/soil/title': 'Order soil',
      'task/soil/status': 'todo',
      'task/idea/topic_id': 'beds',
      'task/idea/title': 'Seed list',
      'task/idea/status': null,
      'spaceitem/area_1/space_id': 'garden',
      'spaceitem/area_1/topic_id': 'shed',
      'task/gate/status': 'done',
      'task/link/status': 'todo',
      'timeentry/e1/task_id': 'gate',
      'timeentry/e1/note': '',
      'timeentry/e1/deleted': false,
      'timeentry/e1/started_at': T0,
      'timeentry/e1/ended_at': expect.any(Number),
    });
    // And the device shows it all, with the rest pulled again.
    const r = session.replica;
    expect(r.tasks.get('gate')).toMatchObject({ title: 'Fix the gate', status: 'done', topic_id: 'shed', old_id: 'PER-7' });
    expect(r.tasks.get('idea')).toMatchObject({ title: 'Seed list', status: null });
    expect(r.topics.get('beds')).toMatchObject({ name: 'Raised beds', space_id: 'garden' });
    expect([...r.moreSpaces.get('shed')!]).toEqual(['garden']);
    // Opened again, there is nothing left to send.
    await r.flush();
    session.sync.stop();
    expect((await new IdbStore().load()).outbox).toEqual([]);
  });

  it('keeps them through an offline start, and sends them once there is a connection', async () => {
    const { db, edit } = await oldCopy();
    await edit('task', 'gate', { title: 'Fix the back gate', interest_id: 'home' });
    db.close();
    const server = upgradedServer();
    server.status = 503;
    const session = newApp(server);
    await session.open();
    expect(session.unsynced).toBe(2);
    // The rows come with the first pull; until then the edit is what there is.
    expect(session.replica.tasks.get('gate')!.title).toBe('Fix the back gate');
    server.status = null;
    await session.sync.cycle();
    session.sync.stop();
    expect(taken(server)).toEqual({ 'task/gate/title': 'Fix the back gate', 'task/gate/space_id': 'home' });
    expect(session.unsynced).toBe(0);
  });

  it("takes an open old tab's last edits along when that tab lets go", async () => {
    const { db, edit } = await oldCopy();
    await edit('task', 'gate', { title: 'Typed before' });
    // The old app's own way out: save what is pending, then close.
    db.addEventListener('versionchange', () => {
      void edit('task', 'gate', { project_id: null }).then(() => db.close());
    });
    const server = upgradedServer();
    const session = newApp(server);
    await session.open();
    session.sync.stop();
    expect(taken(server)).toEqual({ 'task/gate/title': 'Typed before', 'task/gate/topic_id': null });
  });

  it('leaves a tab of the old app with its edits, and says to reload it', async () => {
    const server = upgradedServer();
    const edit = { entity: 'task', id: 'gate', field: 'project_id', value: null, hlc: hlc(T0, NODE) };
    const res = await server.fetch('/api/sync/push', { method: 'POST', body: JSON.stringify({ client_id: NODE, changes: [edit] }) });
    expect([res.status, await res.json()]).toEqual([426, { error: { code: 'old_client', message: UPDATED } }]);
    expect((await server.fetch('/api/sync/pull?since=0')).status).toBe(426);
    expect(taken(server)).toEqual({});
  });
});

describe('a tab older than the server', () => {
  it('keeps its edits, stops, and asks for a reload, after a while offline too', async () => {
    const server = upgradedServer();
    const session = newApp(server);
    await session.open();
    server.status = 503;
    session.replica.edit('task', 'gate', { title: 'Typed in the old tab' });
    await vi.waitFor(() => expect(session.sync.connection).toBe('offline'));
    server.status = null;
    server.newer = true;
    session.sync.request();
    await vi.waitFor(() => expect(session.reload).toBe(UPDATED));
    expect([session.sync.connection, session.unsynced]).toEqual(['stopped', 1]);
    // What is typed after that is kept as well.
    session.replica.edit('task', 'gate', { do_on: '2026-12-24' });
    await session.replica.flush();
    expect((await new IdbStore().load()).outbox.map((o) => o.value)).toEqual(['Typed in the old tab', '2026-12-24']);

    // The app a reload brings speaks the server's API again.
    server.newer = false;
    const reloaded = newApp(server);
    await reloaded.open();
    reloaded.sync.stop();
    expect(reloaded.unsynced).toBe(0);
    expect(server.log.at(-1)).toMatchObject({ field: 'do_on', value: '2026-12-24' });
  });
});
