import { describe, expect, it } from 'vitest';
import { MemoryStore } from './persist';
import { Replica, uuidv7 } from './replica.svelte';
import { hlc } from './test/fake-server';
import { isNote, type LoggedChange } from './types';

function remote(field: string, value: unknown, ms: number, agent?: string, id = 'i1'): LoggedChange {
  return { entity: 'task', id, field, value, hlc: hlc(ms), seq: ms, author: 'Nikhil', ...(agent ? { agent } : {}) };
}

describe('Replica', () => {
  it('applies a local edit at once and queues it', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const id = r.create('task', { space_id: 's', title: 'Buy milk' });
    expect(r.tasks.get(id)?.title).toBe('Buy milk');
    expect(r.tasks.get(id)?.status).toBe('todo');
    expect(r.outbox.map((c) => c.field)).toEqual(['space_id', 'title']);
    expect(r.outbox[0]!.hlc.endsWith('-web-test0001')).toBe(true);
  });

  it('takes habits and check-ins, and skips kinds it does not know', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const pulled = (entity: string, id: string, field: string, value: unknown, ms: number) =>
      ({ entity, id, field, value, hlc: hlc(ms), seq: ms, author: 'Nikhil' }) as unknown as LoggedChange;
    r.applyRemote(pulled('habit', 'h1', 'schedule', { days: [1, 3] }, 1000), true);
    r.applyRemote(pulled('checkin', 'h1_20261207', 'count', 2, 1001), true);
    expect(r.habits.get('h1')).toMatchObject({ schedule: { days: [1, 3] }, target: 1, archived: false });
    expect(r.checkins.get('h1_20261207')).toMatchObject({ count: 2, skipped: false });
    expect(r.applyRemote(pulled('reminder', 'x', 'name', 'later', 1002), true)).toBe(false);
  });

  it('takes estimates and time budgets, and fills them in on rows saved before it knew them', async () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const pulled = (entity: string, id: string, field: string, value: unknown, ms: number) =>
      ({ entity, id, field, value, hlc: hlc(ms), seq: ms, author: 'Nikhil' }) as unknown as LoggedChange;
    r.applyRemote(pulled('task', 'i1', 'estimate', 90, 1000), true);
    r.applyRemote(pulled('space', 's1', 'weekly_min', 2400, 1001), true);
    r.applyRemote(pulled('interest', 'n1', 'budget', { s1: 240 }, 1002), true);
    expect(r.tasks.get('i1')).toMatchObject({ estimate: 90, do_on: null });
    expect(r.spaces.get('s1')).toMatchObject({ weekly_min: 2400, day_min: null });
    expect(r.interests.get('n1')?.budget).toEqual({ s1: 240 });

    const store = new MemoryStore();
    const row = { id: 'h1', deleted: false, created: 1, updated: 1, name: 'Read' };
    await store.putRows([{ key: 'habit:h1', entity: 'habit', row, hlc: { name: hlc(1) } } as never], []);
    const saved = new Replica(store, 'web-test0001');
    saved.load(await store.load());
    expect(saved.habits.get('h1')).toMatchObject({ name: 'Read', minutes: null, target: 1 });
  });

  it('takes areas and the area a task sits under', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const pulled = (entity: string, id: string, field: string, value: unknown, ms: number) =>
      ({ entity, id, field, value, hlc: hlc(ms), seq: ms, author: 'Nikhil' }) as unknown as LoggedChange;
    expect(r.applyRemote(pulled('interest', 'n1', 'name', 'Rust', 1000), true)).toBe(true);
    r.applyRemote(pulled('task', 'i1', 'interest_id', 'n1', 1001), true);
    expect(r.interests.get('n1')).toMatchObject({ name: 'Rust', state: 'someday', why: '' });
    expect(r.tasks.get('i1')?.interest_id).toBe('n1');
  });

  it('takes links, canvases, placements and frames', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const pulled = (entity: string, id: string, field: string, value: unknown, ms: number) =>
      ({ entity, id, field, value, hlc: hlc(ms), seq: ms, author: 'Nikhil' }) as unknown as LoggedChange;
    r.applyRemote(pulled('link', 'l1', 'kind', 'blocks', 1000), true);
    r.applyRemote(pulled('canvas', 'canvas_p1', 'project_id', 'p1', 1001), true);
    r.applyRemote(pulled('placement', 'x1', 'rect', '24,52,232,96', 1002), true);
    r.applyRemote(pulled('frame', 'f1', 'lane', 'done', 1003), true);
    expect(r.links.get('l1')).toMatchObject({ kind: 'blocks', from_id: null, to_id: null });
    expect(r.canvases.get('canvas_p1')).toMatchObject({ project_id: 'p1', interest_id: null });
    expect(r.placements.get('x1')).toMatchObject({ rect: '24,52,232,96', task_id: null });
    expect(r.frames.get('f1')).toMatchObject({ lane: 'done', name: '', color: '' });
  });

  it('takes a note mark, and reads a task saved before kinds as a task', async () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.applyRemote(remote('kind', 'note', 1000), true);
    expect(r.tasks.get('i1')?.kind).toBe('note');
    expect(isNote(r.tasks.get('i1')!)).toBe(true);

    const store = new MemoryStore();
    const row = { id: 't1', deleted: false, created: 1, updated: 1, title: 'Old' };
    await store.putRows([{ key: 'task:t1', entity: 'task', row, hlc: { title: hlc(1) } } as never], []);
    const saved = new Replica(store, 'web-test0001');
    saved.load(await store.load());
    expect(saved.tasks.get('t1')?.kind).toBe('task');
    expect(isNote(saved.tasks.get('t1')!)).toBe(false);
  });

  it('keeps the newest change per field, whichever arrives first', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    expect(r.applyRemote(remote('title', 'new', 2000), true)).toBe(true);
    expect(r.applyRemote(remote('title', 'old', 1000), true)).toBe(false);
    r.applyRemote(remote('status', 'done', 1500), true);
    const task = r.tasks.get('i1')!;
    expect(task.title).toBe('new');
    expect(task.completed).toBe(1500);
    expect(task.created).toBe(1500);
    expect(task.updated).toBe(2000);
  });

  it('clears the number when a task moves space', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.applyRemote(remote('space_id', 'w', 1000), false);
    r.applyRemote(remote('number', 4, 1001), false);
    r.applyRemote(remote('space_id', 'p', 1002), false);
    expect(r.tasks.get('i1')!.number).toBeNull();
  });

  it('marks an agent change and undoes it back to the old value', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.applyRemote(remote('priority', 3, 1000), true);
    r.applyRemote(remote('priority', 1, 2000, 'claude'), true);
    r.applyRemote(remote('priority', 2, 3000, 'claude'), true);
    const mark = r.agentEdits.get('task/i1/priority')!;
    expect(mark.agent).toBe('claude');
    expect(mark.prev).toBe(3);

    r.undoAgentEdit(mark);
    expect(r.tasks.get('i1')!.priority).toBe(3);
    expect(r.agentEdits.get(mark.key)).toMatchObject({ agent: 'claude', settled: 'undone' });
    expect(r.outbox.at(-1)).toMatchObject({ field: 'priority', value: 3 });
  });

  it('undoes a task an agent made by deleting it', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.applyRemote(remote('title', 'From n8n', 1000, 'n8n', 'i2'), true);
    r.applyRemote(remote('status', 'in_progress', 1000, 'n8n', 'i2'), true);
    r.undoAgentEdit(r.agentEdits.get('task/i2/made')!);
    expect(r.tasks.get('i2')!.deleted).toBe(true);
    expect([...r.agentEdits.values()].map((e) => e.settled)).toEqual(['undone', 'undone']);
  });

  it('still says an agent made a task after it changes the title again', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.applyRemote(remote('title', 'From n8n', 1000, 'n8n', 'i2'), true);
    r.applyRemote(remote('title', 'Renamed', 9000, 'claude', 'i2'), true);
    expect(r.agentEdits.get('task/i2/made')).toMatchObject({ agent: 'n8n', created: true, at: 1000 });
    expect(r.agentEdits.get('task/i2/title')).toMatchObject({ agent: 'claude', created: false, prev: 'From n8n' });
  });

  it("doesn't mark the first full pull, server numbers or the person's own changes", () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.applyRemote(remote('title', 'a', 1000, 'claude'), false);
    r.applyRemote(remote('number', 9, 1001, 'claude'), true);
    r.applyRemote(remote('title', 'b', 1002), true);
    expect(r.agentEdits.size).toBe(0);
  });

  it('keeps an agent change after the person edits that field, with nothing to undo', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.applyRemote(remote('title', 'a', 1000), true);
    r.applyRemote(remote('title', 'b', 2000, 'claude'), true);
    r.edit('task', 'i1', { title: 'c' });
    expect(r.agentEdits.get('task/i1/title')).toMatchObject({ agent: 'claude', settled: 'changed' });
    r.undoAgentEdit(r.agentEdits.get('task/i1/title')!);
    expect(r.tasks.get('i1')!.title).toBe('c');
  });

  it("settles an agent change under the person's newer edit from another device", () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.applyRemote(remote('title', 'a', 1000), true);
    r.applyRemote(remote('title', 'b', 2000, 'claude'), true);
    r.applyRemote(remote('title', 'c', 3000), true);
    expect(r.agentEdits.get('task/i1/title')?.settled).toBe('changed');

    // The agent changes it again: undo goes back to the person's value.
    r.applyRemote(remote('title', 'd', 4000, 'claude'), true);
    expect(r.agentEdits.get('task/i1/title')).toMatchObject({ value: 'd', prev: 'c' });
    expect(r.agentEdits.get('task/i1/title')?.settled).toBeUndefined();
    r.undoAgentEdit(r.agentEdits.get('task/i1/title')!);
    expect(r.tasks.get('i1')!.title).toBe('c');
  });

  it('saves to the store and loads back the same state', async () => {
    const store = new MemoryStore();
    const r = new Replica(store, 'web-test0001');
    r.applyRemote(remote('title', 'a', 1000), true);
    r.applyRemote(remote('title', 'b', 2000, 'claude'), true);
    r.create('task', { space_id: 's', title: 'local' });
    r.setCursor(2000);
    await r.flush();

    const again = new Replica(store, 'web-test0001');
    again.load(await store.load());
    expect(again.tasks.get('i1')!.title).toBe('b');
    expect(again.agentEdits.size).toBe(1);
    expect(again.outbox).toHaveLength(2);
    expect(again.cursor).toBe(2000);
    // The loaded clocks still decide: an older change can't win.
    expect(again.applyRemote(remote('title', 'z', 1500), true)).toBe(false);
    // New edits keep counting after the loaded ones.
    const last = again.outbox.at(-1)!.n;
    again.edit('task', 'i1', { title: 'later' });
    expect(again.outbox.at(-1)!.n).toBeGreaterThan(last);
  });

  it('numbers two tabs\' outbox items apart', () => {
    const store = new MemoryStore();
    const a = new Replica(store, 'web-test0001-aaaa');
    const b = new Replica(store, 'web-test0001-bbbb');
    a.edit('task', 'i1', { title: 'from a' });
    b.edit('task', 'i2', { title: 'from b' });
    expect(a.outbox[0]!.n).not.toBe(b.outbox[0]!.n);
  });

  it('makes time-ordered v7 ids', () => {
    const a = uuidv7(1000);
    const b = uuidv7(2000);
    expect(a).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
    expect(a < b).toBe(true);
  });
});

describe('Replica load', () => {
  it('shows an edit whose row was not saved before the tab closed', async () => {
    const store = new MemoryStore();
    const first = new Replica(store, 'web-test0001');
    first.applyRemote(remote('title', 'Buy milk', 1000), true);
    await first.flush();
    first.edit('task', 'i1', { title: 'Buy oat milk' });
    // The outbox is saved; the row's 50ms write never happens.
    await Promise.resolve();
    expect(store.rows.get('task/i1')?.row).toMatchObject({ title: 'Buy milk' });

    const next = new Replica(store, 'web-test0001');
    next.load(await store.load());
    expect(next.tasks.get('i1')?.title).toBe('Buy oat milk');
    expect(next.outbox).toHaveLength(1);
  });
});

describe('Replica device writes', () => {
  class FailingStore extends MemoryStore {
    fail = false;
    override async putRows(rows: Parameters<MemoryStore['putRows']>[0], deleted: string[]) {
      if (this.fail) throw new Error('disk full');
      return super.putRows(rows, deleted);
    }
  }

  it('saves the pull cursor only after the rows it covers', async () => {
    const store = new FailingStore();
    const r = new Replica(store, 'web-test0001');
    r.applyRemote(remote('title', 'Buy milk', 1000), true);
    await r.flush();
    r.setCursor(1000);
    await r.flush();
    expect(store.rows.size).toBe(1);
    expect(store.meta.get('cursor')).toBe(1000);
  });

  it('stops moving the cursor after a failed write, and says so once', async () => {
    const store = new FailingStore();
    const r = new Replica(store, 'web-test0001');
    const seen: unknown[] = [];
    r.onWriteError = (e) => seen.push(e);
    store.fail = true;
    r.applyRemote(remote('title', 'Buy milk', 1000), true);
    await r.flush();
    r.setCursor(1000);
    r.applyRemote(remote('title', 'Buy oat milk', 2000), true);
    await r.flush();
    r.setCursor(2000);
    await r.flush();
    expect(store.meta.has('cursor')).toBe(false);
    expect(seen).toHaveLength(1);
  });

  it('resets the saved cursor when it clears the device', async () => {
    const store = new MemoryStore();
    const r = new Replica(store, 'web-test0001');
    r.applyRemote(remote('title', 'Buy milk', 1000), true);
    r.setCursor(1000);
    await r.flush();
    await r.clear();
    expect(store.meta.has('cursor')).toBe(false);
    expect(store.rows.size).toBe(0);
  });

  it("doesn't save a tab's cursor over a copy another tab rebuilt", async () => {
    const store = new MemoryStore();
    const a = new Replica(store, 'web-test000a');
    const b = new Replica(store, 'web-test000b');
    a.load(await store.load());
    b.load(await store.load());
    a.setCursor(40);
    await a.flush();
    expect(store.meta.get('cursor')).toBe(40);

    // b starts over; a, still on the old copy, saves a cursor past rows b has yet to pull.
    await b.clear();
    a.setCursor(50);
    await a.flush();
    expect(store.meta.get('cursor')).toBeUndefined();
    b.setCursor(3);
    await b.flush();
    expect(store.meta.get('cursor')).toBe(3);

    // A tab opened now is on the new copy.
    const c = new Replica(store, 'web-test000c');
    c.load(await store.load());
    c.setCursor(9);
    await c.flush();
    expect(store.meta.get('cursor')).toBe(9);
  });

  it('saves an edit to the outbox at once, even while rows are still being written', async () => {
    const store = new MemoryStore();
    store.putRows = () => new Promise(() => {}); // a row write that never ends
    const r = new Replica(store, 'web-test0001');
    r.edit('task', 'a', { title: 'first' });
    void r.flush();
    r.edit('task', 'a', { title: 'second' });
    await new Promise((res) => setTimeout(res, 0));
    expect([...store.outbox.values()].map((i) => i.value)).toEqual(['first', 'second']);

    // A settled change leaves the outbox in order after it was put there.
    r.settle(r.outbox.map((i) => i.n));
    await new Promise((res) => setTimeout(res, 0));
    expect(store.outbox.size).toBe(0);
  });

  it('keeps what each edit replaced, and an older server value that came in under it', async () => {
    const store = new MemoryStore();
    const r = new Replica(store, 'web-test0001');
    r.applyRemote(remote('title', 'one', 1000), false);
    r.edit('task', 'i1', { title: 'mine', due: '2026-12-24' });
    expect(r.outbox.map((i) => i.prev)).toEqual([
      { value: 'one', hlc: hlc(1000) },
      { value: null, hlc: null },
    ]);
    // Older than mine, so mine still shows; but it's what's under mine now.
    const at = Number(r.outbox[0]!.hlc.split('-')[0]) - 1;
    r.applyRemote(remote('title', 'theirs', at), false);
    expect(r.tasks.get('i1')!.title).toBe('mine');
    expect(r.outbox[0]!.prev).toEqual({ value: 'theirs', hlc: hlc(at) });
    await r.flush();
    expect(store.outbox.get(r.outbox[0]!.n)!.prev).toEqual({ value: 'theirs', hlc: hlc(at) });
  });
});
