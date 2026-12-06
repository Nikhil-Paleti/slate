import 'fake-indexeddb/auto';
import { describe, expect, it } from 'vitest';
import { IdbStore } from './persist';
import { blank } from './types';

describe('IdbStore', () => {
  it('keeps rows, outbox, agent marks and the cursor', async () => {
    const store = new IdbStore('slate-test-1');
    const row = { ...blank('issue', 'i1'), title: 'Buy milk', labels: ['l1'] };
    await store.putRows([{ key: 'issue/i1', entity: 'issue', row, hlc: { title: 'x' } }], []);
    await store.putOutbox([{ n: 1, entity: 'issue', id: 'i1', field: 'title', value: 'Buy milk', hlc: 'x' }]);
    await store.putAgentEdits(
      [
        {
          key: 'issue/i1/title',
          entity: 'issue',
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
});
