import 'fake-indexeddb/auto';
import { describe, expect, it } from 'vitest';
import { openDB } from 'idb';
import { IdbStore, MemoryStore, mergeRecord, type RowRecord, type Store } from './persist';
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

  it('opens the copy again when the browser closed it under the tab', async () => {
    const store = new IdbStore('slate-test-reopen');
    await store.setMeta('cursor', 3);
    // What Safari does to a tab left in the background.
    (await (store as unknown as { db: Promise<{ close(): void }> }).db).close();
    await Promise.all([
      store.putOutbox([{ n: 1, entity: 'task', id: 'i1', field: 'title', value: 'a', hlc: 'x' }]),
      store.putOutbox([{ n: 2, entity: 'task', id: 'i1', field: 'title', value: 'b', hlc: 'y' }]),
    ]);
    const snap = await store.load();
    expect(snap.outbox.map((i) => i.n)).toEqual([1, 2]);
    expect(snap.meta.get('cursor')).toBe(3);
  });

  it("doesn't open the copy again after closing it on purpose", async () => {
    const store = new IdbStore('slate-test-wiped');
    await store.wipe();
    await expect(store.setMeta('cursor', 1)).rejects.toMatchObject({ name: 'InvalidStateError' });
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

  it('moves a version 1 copy from issues to tasks, keeping unsent changes', async () => {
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
    await old.put('outbox', { n: 1, entity: 'issue', id: 'i1', field: 'title', value: 'Milk', hlc: 'a' });
    await old.put('outbox', { n: 2, entity: 'checkitem', id: 'k1', field: 'issue_id', value: 'i1', hlc: 'b' });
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

  it("keeps another tab's newer fields when a tab saves its copy of a row", async () => {
    for (const store of [new IdbStore('slate-test-merge'), new MemoryStore()] as Store[]) {
      const key = 'task/i1';
      const rec = (row: object, hlc: Record<string, string>): RowRecord => ({
        key,
        entity: 'task',
        row: { ...blank('task', 'i1'), ...row },
        hlc,
      });
      // One tab pulled a new title and a done status.
      await store.putRows(
        [rec({ title: 'New', status: 'done', completed: 5, created: 2, updated: 5 }, { title: 'b', status: 'b' })],
        [],
      );
      // An idle tab, still holding the old title, sets a priority.
      await store.putRows(
        [rec({ title: 'Old', status: 'todo', priority: 2, created: 1, updated: 6 }, { title: 'a', status: 'a', priority: 'c' })],
        [],
      );
      const [saved] = (await store.load()).rows;
      expect(saved!.row).toMatchObject({ title: 'New', status: 'done', completed: 5, priority: 2, created: 1, updated: 6 });
      expect(saved!.hlc).toEqual({ title: 'b', status: 'b', priority: 'c' });
    }
  });

  it('merges a row field by field, the newer clock winning', () => {
    const a: RowRecord = { key: 'k', entity: 'task', row: { ...blank('task', 'x'), title: 'A' }, hlc: { title: '2' } };
    const b: RowRecord = { key: 'k', entity: 'task', row: { ...blank('task', 'x'), title: 'B' }, hlc: { title: '2' } };
    expect(mergeRecord(a, b).row).toMatchObject({ title: 'A' });
    expect(mergeRecord(undefined, b)).toBe(b);
  });

  it('puts back a refused field over the saved copy, unless a newer change was saved', () => {
    const row = (title: string, status = 'todo') => ({ ...blank('task', 'x'), title, status }) as never;
    const saved: RowRecord = { key: 'k', entity: 'task', row: row('Refused', 'done'), hlc: { title: '5', status: '6' } };
    // title back to its old value and clock; status had none before.
    const back: RowRecord = { key: 'k', entity: 'task', row: row('Old'), hlc: { title: '3' }, undo: { title: ['4', '5'], status: ['6'] } };
    const merged = mergeRecord(saved, back);
    expect(merged.row).toMatchObject({ title: 'Old', status: 'todo', completed: null });
    expect(merged.hlc).toEqual({ title: '3' });
    expect('undo' in merged).toBe(false);

    // Another tab saved a newer title since: it stays.
    const newer: RowRecord = { ...saved, row: row('Newer', 'done'), hlc: { title: '7', status: '6' } };
    expect(mergeRecord(newer, back).row).toMatchObject({ title: 'Newer', status: 'todo' });
    expect('undo' in mergeRecord(undefined, back)).toBe(false);
  });

  it('saves the cursor only for the copy it belongs to', async () => {
    const store = new IdbStore('slate-test-epoch');
    expect(await store.putCursor(10, 0)).toBe(true);
    expect(await store.clearRows()).toBe(1);
    expect(await store.putCursor(20, 0)).toBe(false);
    expect((await store.load()).meta.get('cursor')).toBeUndefined();
    expect(await store.putCursor(5, 1)).toBe(true);
    const meta = (await store.load()).meta;
    expect([meta.get('cursor'), meta.get('epoch')]).toEqual([5, 1]);
  });
});
