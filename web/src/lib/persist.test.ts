import 'fake-indexeddb/auto';
import { describe, expect, it } from 'vitest';
import { openDB } from 'idb';
import { IdbStore } from './persist';
import { blank } from './types';

describe('IdbStore', () => {
  it('keeps rows, outbox, agent marks and the cursor', async () => {
    const store = new IdbStore('slate-test-1');
    const row = { ...blank('task', 'i1'), title: 'Buy milk', labels: ['l1'] };
    await store.putRows([{ key: 'task/i1', entity: 'task', row, hlc: { title: 'x' } }], []);
    await store.putOutbox([{ n: 1, entity: 'task', id: 'i1', field: 'title', value: 'Buy milk', hlc: 'x' }]);
    await store.putAgentEdits(
      [
        {
          key: 'task/i1/title',
          entity: 'task',
          id: 'i1',
          field: 'title',
          agent: 'claude',
          value: 'Buy milk',
          prev: 'Milk',
          hadPrev: true,
          created: false,
          at: 1,
        },
      ],
      [],
    );
    await store.setMeta('cursor', 12);

    const snap = await store.load();
    expect(snap.rows[0]!.row).toEqual(row);
    expect(snap.outbox).toHaveLength(1);
    expect(snap.agentEdits).toHaveLength(1);
    expect(snap.meta.get('cursor')).toBe(12);
  });

  it('clears rows but keeps unsent changes, and wipes everything', async () => {
    const store = new IdbStore('slate-test-2');
    await store.putRows([{ key: 'space/w', entity: 'space', row: blank('space', 'w'), hlc: {} }], []);
    await store.putOutbox([{ n: 1, entity: 'space', id: 'w', field: 'name', value: 'Work', hlc: 'x' }]);
    await store.setMeta('cursor', 3);
    await store.clearRows();
    let snap = await store.load();
    expect(snap.rows).toHaveLength(0);
    expect(snap.outbox).toHaveLength(1);
    expect(snap.meta.has('cursor')).toBe(false);

    await store.wipe();
    snap = await new IdbStore('slate-test-2').load();
    expect(snap.outbox).toHaveLength(0);
  });

  it('moves a version 1 copy to tasks, keeping unsent changes', async () => {
    const name = 'slate-test-v1';
    const old = await openDB(name, 1, {
      upgrade(db) {
        db.createObjectStore('rows', { keyPath: 'key' });
        db.createObjectStore('outbox', { keyPath: 'n' });
        db.createObjectStore('agentEdits', { keyPath: 'key' });
        db.createObjectStore('meta');
      },
    });
    await old.put('rows', { key: 'task/i1', entity: 'task', row: { id: 'i1' }, hlc: {} });
    await old.put('outbox', { n: 1, entity: 'task', id: 'i1', field: 'title', value: 'Milk', hlc: 'a' });
    await old.put('outbox', { n: 2, entity: 'checkitem', id: 'k1', field: 'task_id', value: 'i1', hlc: 'b' });
    await old.put('outbox', { n: 3, entity: 'space', id: 's1', field: 'name', value: 'Home', hlc: 'c' });
    await old.put('agentEdits', { key: 'task/i1/title', entity: 'task' });
    await old.put('meta', 12, 'cursor');
    await old.put('meta', 'mac', 'node');
    old.close();

    const snap = await new IdbStore(name).load();
    expect(snap.rows).toEqual([]);
    expect(snap.agentEdits).toEqual([]);
    expect(snap.meta.has('cursor')).toBe(false);
    expect(snap.meta.get('node')).toBe('mac');
    expect(snap.outbox.map((o) => [o.n, o.entity, o.field])).toEqual([
      [1, 'task', 'title'],
      [2, 'checkitem', 'task_id'],
      [3, 'space', 'name'],
    ]);
  });

  it('pulls everything again once it knows interests, keeping rows and unsent changes', async () => {
    const name = 'slate-test-v2';
    const old = await openDB(name, 2, {
      upgrade(db) {
        db.createObjectStore('rows', { keyPath: 'key' });
        db.createObjectStore('outbox', { keyPath: 'n' });
        db.createObjectStore('agentEdits', { keyPath: 'key' });
        db.createObjectStore('meta');
      },
    });
    await old.put('rows', { key: 'task/i1', entity: 'task', row: { id: 'i1' }, hlc: {} });
    await old.put('outbox', { n: 1, entity: 'task', id: 'i1', field: 'title', value: 'Milk', hlc: 'a' });
    await old.put('meta', 40, 'cursor');
    old.close();

    const snap = await new IdbStore(name).load();
    expect(snap.rows).toHaveLength(1);
    expect(snap.outbox).toHaveLength(1);
    expect(snap.meta.has('cursor')).toBe(false);
  });

  it('pulls everything again once it knows notes', async () => {
    const name = 'slate-test-v3';
    const old = await openDB(name, 3, {
      upgrade(db) {
        db.createObjectStore('rows', { keyPath: 'key' });
        db.createObjectStore('outbox', { keyPath: 'n' });
        db.createObjectStore('agentEdits', { keyPath: 'key' });
        db.createObjectStore('meta');
      },
    });
    await old.put('rows', { key: 'project/p1', entity: 'project', row: { id: 'p1' }, hlc: {} });
    await old.put('meta', 40, 'cursor');
    old.close();

    const snap = await new IdbStore(name).load();
    expect(snap.rows).toHaveLength(1);
    expect(snap.meta.has('cursor')).toBe(false);
  });

  it('pulls everything again once it knows settings', async () => {
    const name = 'slate-test-v4';
    const old = await openDB(name, 4, {
      upgrade(db) {
        db.createObjectStore('rows', { keyPath: 'key' });
        db.createObjectStore('outbox', { keyPath: 'n' });
        db.createObjectStore('agentEdits', { keyPath: 'key' });
        db.createObjectStore('meta');
      },
    });
    await old.put('rows', { key: 'task/t1', entity: 'task', row: { id: 't1' }, hlc: {} });
    await old.put('meta', 40, 'cursor');
    old.close();

    const snap = await new IdbStore(name).load();
    expect(snap.rows).toHaveLength(1);
    expect(snap.meta.has('cursor')).toBe(false);
  });

  it('pulls everything again once it knows links and canvases', async () => {
    const name = 'slate-test-v5';
    const old = await openDB(name, 5, {
      upgrade(db) {
        db.createObjectStore('rows', { keyPath: 'key' });
        db.createObjectStore('outbox', { keyPath: 'n' });
        db.createObjectStore('agentEdits', { keyPath: 'key' });
        db.createObjectStore('meta');
      },
    });
    await old.put('rows', { key: 'task/t1', entity: 'task', row: { id: 't1' }, hlc: {} });
    await old.put('meta', 40, 'cursor');
    old.close();

    const snap = await new IdbStore(name).load();
    expect(snap.rows).toHaveLength(1);
    expect(snap.meta.has('cursor')).toBe(false);
  });

  it('waits for a tab on an older version, and lets go for a newer one', async () => {
    // A tab still running the old app, which knows nothing of letting go.
    const old = await openDB('slate-test-tabs', 5, {
      upgrade(db) {
        for (const name of ['rows', 'outbox', 'agentEdits']) db.createObjectStore(name, { keyPath: name === 'outbox' ? 'n' : 'key' });
        db.createObjectStore('meta');
      },
    });
    const store = new IdbStore('slate-test-tabs');
    const said: string[] = [];
    store.events = {
      blocked: () => said.push('blocked'),
      beforeClose: async () => void said.push('saved'),
      replaced: () => said.push('let go'),
    };
    const loading = store.load();
    await new Promise((r) => setTimeout(r, 20));
    expect(said).toEqual(['blocked']);
    old.close();
    expect((await loading).rows).toEqual([]);

    // Now a newer app opens it in another tab: this one saves, then lets go.
    const newer = await openDB('slate-test-tabs', 7);
    expect(said).toEqual(['blocked', 'saved', 'let go']);
    expect(newer.version).toBe(7);
    newer.close();
  });
});
