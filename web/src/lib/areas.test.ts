import { describe, expect, it } from 'vitest';
import { projectArchived, taskArchived } from './archive';
import {
  addArea,
  addedAreas,
  areaItemId,
  inNothing,
  ownIn,
  removeArea,
  setAreas,
  taskAreas,
  topicAreas,
} from './areas';
import { canvasId, placementId } from './canvas';
import { interestFacts, sortedInterests } from './interests';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import type { Interest } from './types';

/** The same rows as the server's own test (src/areas.rs). */
function seed() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('space', 'p', { name: 'Personal', key: 'PER' });
  for (const [id, position] of [['home', 'a'], ['garden', 'b'], ['trips', 'c']] as const) {
    r.edit('interest', id, { name: id, state: 'active', position });
  }
  r.edit('project', 'shed', { space_id: 'p', name: 'Shed', interest_id: 'home', status: 'active' });
  r.edit('task', 't-shed', { space_id: 'p', project_id: 'shed' });
  r.edit('task', 't-both', { space_id: 'p', project_id: 'shed' });
  r.edit('task', 't-own', { space_id: 'p', interest_id: 'home' });
  r.edit('task', 't-far', { space_id: 'p' });
  r.edit('task', 't-loose', { space_id: 'p' });
  const item = (end: 'project_id' | 'task_id', id: string, area: string) =>
    r.edit('areaitem', areaItemId(id, area), { interest_id: area, [end]: id });
  item('project_id', 'shed', 'garden');
  item('task_id', 't-both', 'trips');
  item('task_id', 't-own', 'trips');
  item('task_id', 't-far', 'trips');
  // Said twice: the topic has it already.
  item('task_id', 't-shed', 'garden');
  return r;
}

const ids = (areas: Interest[]) => areas.map((a) => a.id);
const of = (r: Replica, id: string) => ids(taskAreas(r.tasks.get(id)!, r));
const topic = (r: Replica) => ids(topicAreas(r.projects.get('shed')!, r));

describe('areas', () => {
  it('puts work in each of its areas, the main one first', () => {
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

  it('tells the areas added by hand from the ones a topic brings', () => {
    const r = seed();
    const added = (id: string) => ids(addedAreas(r.tasks.get(id)!, r));
    expect(added('t-both')).toEqual(['trips']);
    expect(added('t-shed')).toEqual([]);
    expect(added('t-own')).toEqual(['home', 'trips']);
    expect(ownIn(r.tasks.get('t-both')!, 'trips', r)).toBe(true);
    expect(ownIn(r.tasks.get('t-both')!, 'home', r)).toBe(false);
    expect(ownIn(r.tasks.get('t-own')!, 'home', r)).toBe(true);
  });

  it('moves the main area on when it is archived, and takes along only what has no other', () => {
    const r = seed();
    r.edit('interest', 'home', { state: 'archived' });
    expect(topic(r)).toEqual(['garden', 'home']);
    expect(projectArchived(r.projects.get('shed')!, r)).toBe(false);
    r.edit('interest', 'garden', { state: 'archived' });
    expect(projectArchived(r.projects.get('shed')!, r)).toBe(true);
    const gone = [...r.tasks.values()].filter((t) => taskArchived(t, r)).map((t) => t.id);
    expect(gone).toEqual(['t-shed']);
    expect(of(r, 't-both')[0]).toBe('trips');
  });

  it('leaves a deleted area out', () => {
    const r = seed();
    r.edit('interest', 'home', { deleted: true });
    expect(topic(r)).toEqual(['garden']);
    expect(of(r, 't-own')).toEqual(['trips']);
  });

  it('counts work in every area and its time in the main one', () => {
    const r = seed();
    const now = Date.now();
    r.edit('timeentry', 'e', { task_id: 't-both', started_at: now - 3_600_000, ended_at: now });
    const facts = interestFacts(
      {
        projects: r.projects,
        interests: r.interests,
        moreAreas: r.moreAreas,
        tasks: r.tasks.values(),
        habits: [],
        checkins: [],
        timeentries: r.timeentries.values(),
      },
      sortedInterests(r.interests.values()),
      'all',
      now,
    );
    const f = (id: string) => facts.get(id)!;
    expect([f('home').openTasks, f('garden').openTasks, f('trips').openTasks]).toEqual([3, 2, 3]);
    expect([f('home').totalMs, f('garden').totalMs, f('trips').totalMs]).toEqual([3_600_000, 0, 0]);
    expect(f('garden').projects.map((p) => p.id)).toEqual(['shed']);
    // Its topic isn't in Trips, so Trips lists it as its own.
    expect(f('trips').loose.map((t) => t.id).sort()).toEqual(['t-both', 't-far', 't-own']);
  });

  it('sets a topic’s areas, main first, one row for each other', () => {
    const r = seed();
    setAreas(r, 'project', 'shed', ['trips', 'home']);
    expect(r.projects.get('shed')!.interest_id).toBe('trips');
    expect(topic(r)).toEqual(['trips', 'home']);
    setAreas(r, 'project', 'shed', ['home', ...topicAreas(r.projects.get('shed')!, r).map((a) => a.id)]);
    expect(topic(r)).toEqual(['home', 'trips']);
    // One taken out and put back is the same row.
    removeArea(r, 'project', 'shed', 'trips');
    addArea(r, 'project', 'shed', 'trips');
    const item = r.areaitems.get(areaItemId('shed', 'trips'))!;
    expect(item).toMatchObject({ interest_id: 'trips', project_id: 'shed', task_id: null, deleted: false });
    const before = r.outbox.length;
    addArea(r, 'project', 'shed', 'trips');
    expect(r.outbox.length).toBe(before);
  });

  it('sets a task’s own areas past the ones its topic brings', () => {
    const r = seed();
    setAreas(r, 'task', 't-shed', ['home', 'garden', 'trips']);
    expect(r.tasks.get('t-shed')!.interest_id).toBeNull();
    expect(ids(addedAreas(r.tasks.get('t-shed')!, r))).toEqual(['trips']);
    setAreas(r, 'task', 't-own', []);
    expect(of(r, 't-own')).toEqual([]);
  });

  it('takes the card off an area’s canvas when work leaves it, and only there', () => {
    const r = seed();
    const at = (area: string) => placementId(canvasId(area), 't-own');
    for (const area of ['home', 'trips']) {
      r.edit('placement', at(area), { canvas_id: canvasId(area), task_id: 't-own', rect: '0,0,232,0', deleted: false });
    }
    removeArea(r, 'task', 't-own', 'home');
    expect(of(r, 't-own')).toEqual(['trips']);
    expect(r.placements.get(at('home'))!.deleted).toBe(true);
    expect(r.placements.get(at('trips'))!.deleted).toBe(false);
  });

  it('keeps the areas when the rows load again, and drops a refused one', () => {
    const r = seed();
    const again = new Replica(new MemoryStore(), 'web-test0002');
    again.load({
      rows: [...r.areaitems.values()].map((row) => ({ key: `areaitem/${row.id}`, entity: 'areaitem', row, hlc: {} })),
      agentEdits: [],
      outbox: [],
      meta: new Map(),
    } as never);
    expect(again.moreAreas.get('t-both')).toEqual(['trips']);
    addArea(r, 'task', 't-loose', 'home');
    addArea(r, 'task', 't-loose', 'garden');
    expect(of(r, 't-loose')).toEqual(['home', 'garden']);
    r.restore(r.outbox.filter((o) => o.entity === 'areaitem' && o.id === areaItemId('t-loose', 'garden')));
    expect(of(r, 't-loose')).toEqual(['home']);
    expect(r.moreAreas.has('t-loose')).toBe(false);
  });
});

