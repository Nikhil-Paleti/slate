import { describe, expect, it } from 'vitest';
import { addItem, checklistCounts, itemsOf, moveItem, removeItem, renameItem, toggleItem } from './checklist';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { hlc } from './test/fake-server';
import type { LoggedChange } from './types';

const list = (r: Replica, issue = 'i1') => itemsOf(r.checkitems.values(), issue);
const texts = (r: Replica, issue = 'i1') => list(r, issue).map((k) => k.text);

describe('checklists', () => {
  it('adds items at the end, in order', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    addItem(r, 'i1', ' Eggs ', list(r));
    addItem(r, 'i1', 'Milk', list(r));
    addItem(r, 'i2', 'Passport', list(r, 'i2'));
    expect(addItem(r, 'i1', '   ', list(r))).toBeNull();
    expect(texts(r)).toEqual(['Eggs', 'Milk']);
    expect(list(r)[0]).toMatchObject({ issue_id: 'i1', done: false });
    expect(r.outbox.filter((c) => c.entity === 'checkitem').length).toBe(12);
  });

  it('ticks, renames, moves and removes', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    for (const t of ['Eggs', 'Milk', 'Bread']) addItem(r, 'i1', t, list(r));
    const [eggs, milk, bread] = list(r);
    toggleItem(r, milk!);
    renameItem(r, bread!, 'Sourdough');
    renameItem(r, eggs!, '  ');
    moveItem(r, list(r), bread!.id, 0);
    expect(texts(r)).toEqual(['Sourdough', 'Eggs', 'Milk']);
    removeItem(r, r.checkitems.get(eggs!.id)!);
    expect(texts(r)).toEqual(['Sourdough', 'Milk']);
    expect(checklistCounts(r.checkitems.values()).get('i1')).toEqual({ done: 1, total: 2 });
    expect(checklistCounts(r.checkitems.values()).get('i2')).toBeUndefined();
  });

  it('takes items made on another device', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const pulled = (id: string, field: string, value: unknown, ms: number) =>
      ({ entity: 'checkitem', id, field, value, hlc: hlc(ms), seq: ms, author: 'Nikhil' }) as LoggedChange;
    r.applyRemote(pulled('k1', 'issue_id', 'i1', 1000), true);
    r.applyRemote(pulled('k1', 'text', 'Eggs', 1001), true);
    r.applyRemote(pulled('k1', 'done', true, 1002), true);
    expect(list(r)).toMatchObject([{ id: 'k1', text: 'Eggs', done: true }]);
    expect(r.agentEdits.size).toBe(0);
  });
});
