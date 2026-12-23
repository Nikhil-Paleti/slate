import { describe, expect, it } from 'vitest';
import { topicArchived, taskArchived } from './archive';
import {
  addSpace,
  addedSpaces,
  spaceItemId,
  inNothing,
  ownIn,
  removeSpace,
  setSpaces,
  taskSpaces,
  topicSpaces,
} from './space-items';
import { canvasId, placementId } from './canvas';
import { spaceFacts, sortedSpaces } from './spaces';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import type { Space } from './types';

/** The same rows as the server's own test (src/spaces.rs). */
function seed() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  for (const [id, position] of [['home', 'a'], ['garden', 'b'], ['trips', 'c']] as const) {
    r.edit('space', id, { name: id, state: 'active', position });
  }
  r.edit('topic', 'shed', { name: 'Shed', space_id: 'home', status: 'active' });
  r.edit('task', 't-shed', { topic_id: 'shed', status: 'todo' });
  r.edit('task', 't-both', { topic_id: 'shed', status: 'todo' });
  r.edit('task', 't-own', { space_id: 'home', status: 'todo' });
  r.edit('task', 't-far', { title: 'Far', status: 'todo' });
  r.edit('task', 't-loose', { title: 'Loose', status: 'todo' });
  const item = (end: 'topic_id' | 'task_id', id: string, space: string) =>
    r.edit('spaceitem', spaceItemId(id, space), { space_id: space, [end]: id });
  item('topic_id', 'shed', 'garden');
  item('task_id', 't-both', 'trips');
  item('task_id', 't-own', 'trips');
  item('task_id', 't-far', 'trips');
  // Said twice: the topic has it already.
  item('task_id', 't-shed', 'garden');
  return r;
}

const ids = (spaces: Space[]) => spaces.map((a) => a.id);
const of = (r: Replica, id: string) => ids(taskSpaces(r.tasks.get(id)!, r));
const topic = (r: Replica) => ids(topicSpaces(r.topics.get('shed')!, r));

describe('spaces', () => {
  it('puts work in each of its spaces, the main one first', () => {
    const r = seed();
    expect(topic(r)).toEqual(['home', 'garden']);
    expect(of(r, 't-shed')).toEqual(['home', 'garden']);
    expect(of(r, 't-both')).toEqual(['home', 'garden', 'trips']);
    expect(of(r, 't-own')).toEqual(['home', 'trips']);
    expect(of(r, 't-far')).toEqual(['trips']);
    expect(of(r, 't-loose')).toEqual([]);
    const loose = [...r.tasks.values()].filter((t) => inNothing(t, r));
    expect(loose.map((t) => t.id)).toEqual(['t-loose']);
  });

  it('tells the spaces added by hand from the ones a topic brings', () => {
    const r = seed();
    const added = (id: string) => ids(addedSpaces(r.tasks.get(id)!, r));
    expect(added('t-both')).toEqual(['trips']);
    expect(added('t-shed')).toEqual([]);
    expect(added('t-own')).toEqual(['home', 'trips']);
    expect(ownIn(r.tasks.get('t-both')!, 'trips', r)).toBe(true);
    expect(ownIn(r.tasks.get('t-both')!, 'home', r)).toBe(false);
    expect(ownIn(r.tasks.get('t-own')!, 'home', r)).toBe(true);
  });

  it('moves the main space on when it is archived, and takes along only what has no other', () => {
    const r = seed();
    r.edit('space', 'home', { state: 'archived' });
    expect(topic(r)).toEqual(['garden', 'home']);
    expect(topicArchived(r.topics.get('shed')!, r)).toBe(false);
    r.edit('space', 'garden', { state: 'archived' });
    expect(topicArchived(r.topics.get('shed')!, r)).toBe(true);
    const gone = [...r.tasks.values()].filter((t) => taskArchived(t, r)).map((t) => t.id);
    expect(gone).toEqual(['t-shed']);
    expect(of(r, 't-both')[0]).toBe('trips');
  });

  it('leaves a deleted space out', () => {
    const r = seed();
    r.edit('space', 'home', { deleted: true });
    expect(topic(r)).toEqual(['garden']);
    expect(of(r, 't-own')).toEqual(['trips']);
  });

  it('counts work in every space and its time in the main one', () => {
    const r = seed();
    const now = Date.now();
    r.edit('timeentry', 'e', { task_id: 't-both', started_at: now - 3_600_000, ended_at: now });
    const facts = spaceFacts(
      {
        topics: r.topics,
        spaces: r.spaces,
        moreSpaces: r.moreSpaces,
        tasks: r.tasks.values(),
        habits: [],
        checkins: [],
        timeentries: r.timeentries.values(),
      },
      sortedSpaces(r.spaces.values()),
      now,
    );
    const f = (id: string) => facts.get(id)!;
    expect([f('home').openTasks, f('garden').openTasks, f('trips').openTasks]).toEqual([3, 2, 3]);
    expect([f('home').totalMs, f('garden').totalMs, f('trips').totalMs]).toEqual([3_600_000, 0, 0]);
    expect(f('garden').topics.map((p) => p.id)).toEqual(['shed']);
    // Its topic isn't in Trips, so Trips lists it as its own.
    expect(f('trips').loose.map((t) => t.id).sort()).toEqual(['t-both', 't-far', 't-own']);
  });

  it('sets a topic’s spaces, main first, one row for each other', () => {
    const r = seed();
    setSpaces(r, 'topic', 'shed', ['trips', 'home']);
    expect(r.topics.get('shed')!.space_id).toBe('trips');
    expect(topic(r)).toEqual(['trips', 'home']);
    setSpaces(r, 'topic', 'shed', ['home', ...topicSpaces(r.topics.get('shed')!, r).map((a) => a.id)]);
    expect(topic(r)).toEqual(['home', 'trips']);
    // One taken out and put back is the same row.
    removeSpace(r, 'topic', 'shed', 'trips');
    addSpace(r, 'topic', 'shed', 'trips');
    const item = r.spaceitems.get(spaceItemId('shed', 'trips'))!;
    expect(item).toMatchObject({ space_id: 'trips', topic_id: 'shed', task_id: null, deleted: false });
    const before = r.outbox.length;
    addSpace(r, 'topic', 'shed', 'trips');
    expect(r.outbox.length).toBe(before);
  });

  it('sets a task’s own spaces past the ones its topic brings', () => {
    const r = seed();
    setSpaces(r, 'task', 't-shed', ['home', 'garden', 'trips']);
    expect(r.tasks.get('t-shed')!.space_id).toBeNull();
    expect(ids(addedSpaces(r.tasks.get('t-shed')!, r))).toEqual(['trips']);
    setSpaces(r, 'task', 't-own', []);
    expect(of(r, 't-own')).toEqual([]);
  });

  it('takes the card off a space’s canvas when work leaves it, and only there', () => {
    const r = seed();
    const at = (space: string) => placementId(canvasId(space), 't-own');
    for (const space of ['home', 'trips']) {
      r.edit('placement', at(space), { canvas_id: canvasId(space), task_id: 't-own', rect: '0,0,232,0', deleted: false });
    }
    removeSpace(r, 'task', 't-own', 'home');
    expect(of(r, 't-own')).toEqual(['trips']);
    expect(r.placements.get(at('home'))!.deleted).toBe(true);
    expect(r.placements.get(at('trips'))!.deleted).toBe(false);
  });

  it('keeps the spaces when the rows load again, and drops a refused one', () => {
    const r = seed();
    const again = new Replica(new MemoryStore(), 'web-test0002');
    again.load({
      rows: [...r.spaceitems.values()].map((row) => ({ key: `spaceitem/${row.id}`, entity: 'spaceitem', row, hlc: {} })),
      agentEdits: [],
      outbox: [],
      meta: new Map(),
    } as never);
    expect(again.moreSpaces.get('t-both')).toEqual(['trips']);
    addSpace(r, 'task', 't-loose', 'home');
    addSpace(r, 'task', 't-loose', 'garden');
    expect(of(r, 't-loose')).toEqual(['home', 'garden']);
    r.restore(r.outbox.filter((o) => o.entity === 'spaceitem' && o.id === spaceItemId('t-loose', 'garden')));
    expect(of(r, 't-loose')).toEqual(['home']);
    expect(r.moreSpaces.has('t-loose')).toBe(false);
  });
});

