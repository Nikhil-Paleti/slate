import 'fake-indexeddb/auto';
import { describe, expect, it } from 'vitest';
import { openDB } from 'idb';
import { IdbStore, MemoryStore, mergeRecord, type RowRecord, type Store } from './persist';
import { oldStores } from './test/old-copy';
import { blank } from './types';

describe('IdbStore', () => {
  it('keeps rows, outbox, agent marks and the cursor', async () => {
    const store = new IdbStore('slate-test-1');
    const row = { ...blank('task', 'i1'), title: 'Buy milk', labels: ['l1'] };
    await store.putRows([{ key: 'task/i1', entity: 'task', row, hlc: { title: 'x' } }], []);
    await store.putOutbox([{ n: 1, entity: 'task', id: 'i1', field: 'title', value: 'Buy milk', hlc: 'x' }]);
    await store.putAgentEdits([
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
    ]);
    await store.setMeta('cursor', 12);

    const snap = await store.load();
    expect(snap.rows[0]!.row).toEqual(row);
    expect(snap.outbox).toHaveLength(1);
    expect(snap.agentEdits).toHaveLength(1);
    expect(snap.meta.get('cursor')).toBe(12);
  });

  it('keeps pictures, through a rebuild but not a wipe', async () => {
    const store = new IdbStore('slate-test-files');
    const file = { id: 'f1', blob: new Blob(['abc'], { type: 'image/png' }), name: 'a.png', state: 'waiting' as const, seen_at: 5 };
    await store.putFile(file);
    await store.putFile({ ...file, id: 'f2' });
    await store.putFile({ ...file, state: 'sent' });
    await store.dropFile('f2');
    await store.clearRows();
    const [kept, ...rest] = await new IdbStore('slate-test-files').allFiles();
    expect(rest).toEqual([]);
    expect(kept).toMatchObject({ id: 'f1', name: 'a.png', state: 'sent', seen_at: 5 });
    await store.wipe();
    expect(await new IdbStore('slate-test-files').allFiles()).toEqual([]);
  });

  it('says so when there is no room for a picture', async () => {
    const store = new IdbStore('slate-test-full');
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (this: IDBObjectStore) {
      throw new DOMException('full', 'QuotaExceededError');
    };
    try {
      const file = { id: 'f1', blob: new Blob(['abc']), name: '', state: 'sent' as const, seen_at: 5 };
      await expect(store.putFile(file)).rejects.toMatchObject({ name: 'QuotaExceededError' });
    } finally {
      IDBObjectStore.prototype.put = put;
    }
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
    const old = await openDB(name, 1, { upgrade: oldStores });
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
    ]);
  });

  it('pulls everything again from any older version, keeping unsent changes and the device settings', async () => {
    for (const version of [2, 3, 4, 5, 6]) {
      const name = `slate-test-v${version}`;
      const old = await openDB(name, version, { upgrade: oldStores });
      await old.put('rows', { key: 'task/i1', entity: 'task', row: { id: 'i1', kind: 'task', status: 'todo' }, hlc: {} });
      await old.put('agentEdits', { key: 'task/i1/title', entity: 'task' });
      await old.put('outbox', { n: 1, entity: 'task', id: 'i1', field: 'title', value: 'Milk', hlc: 'a', prev: { value: 'Mil', hlc: '0' } });
      await old.put('meta', 40, 'cursor');
      await old.put('meta', 2, 'epoch');
      old.close();

      const snap = await new IdbStore(name).load();
      expect([snap.rows, snap.agentEdits]).toEqual([[], []]);
      expect(snap.outbox.map((o) => [o.field, o.value])).toEqual([['title', 'Milk']]);
      expect([snap.meta.has('cursor'), snap.meta.get('epoch')]).toEqual([false, 2]);
    }
  });

  it('has a place for pictures, new or upgraded, which clearing the rows leaves and a wipe takes', async () => {
    const old = await openDB('slate-test-files-old', 6, { upgrade: oldStores });
    old.close();
    for (const name of ['slate-test-files-old', 'slate-test-files-new']) {
      const store = new IdbStore(name);
      await store.load();
      const files = async () => {
        const db = await openDB(name);
        const all = db.objectStoreNames.contains('files') ? await db.getAll('files') : null;
        db.close();
        return all;
      };
      const db = await openDB(name);
      await db.put('files', { id: 'f1', name: 'a.png' });
      db.close();
      await store.clearRows();
      expect(await files()).toEqual([{ id: 'f1', name: 'a.png' }]);
      await store.wipe();
      expect(await new IdbStore(name).load()).toMatchObject({ rows: [], outbox: [] });
      expect(await files()).toEqual([]);
    }
  });

  it('waits for a tab on an older version, and lets go for a newer one', async () => {
    // A tab still running the old app, which knows nothing of letting go.
    const old = await openDB('slate-test-tabs', 5, { upgrade: oldStores });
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
    const newer = await openDB('slate-test-tabs', 8);
    expect(said).toEqual(['blocked', 'saved', 'let go']);
    expect(newer.version).toBe(8);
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
