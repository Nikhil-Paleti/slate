import { describe, expect, it } from 'vitest';
import { addArea, setAreas, taskAreas, topicAreas } from './areas';
import { canvasId, cardsOn, framesOn, place } from './canvas';
import { addLink } from './links';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { createTopic, deleteArea, heldBy, makeArea, moveTopic, unsorted } from './topics';

/** Home, Garden and Trips; Shed in Home and Garden, Beds in Garden alone. */
function seed() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('space', 'p', { name: 'Personal', key: 'PER' });
  for (const [id, position] of [['home', 'a'], ['garden', 'b'], ['trips', 'c']] as const) {
    r.edit('interest', id, { name: id, state: 'active', position, color: `${id}-color` });
  }
  r.edit('project', 'shed', { space_id: 'p', name: 'Shed', interest_id: 'home', description: 'Oak', position: 'a' });
  addArea(r, 'project', 'shed', 'garden');
  r.edit('project', 'beds', { space_id: 'p', name: 'Beds', interest_id: 'garden', position: 'b' });
  r.edit('project', 'old', { space_id: 'p', name: 'Old', position: 'c' });
  r.edit('task', 'wood', { space_id: 'p', title: 'Buy wood', project_id: 'shed' });
  r.edit('task', 'roof', { space_id: 'p', title: 'Roof', project_id: 'shed', kind: 'note' });
  r.edit('task', 'dig', { space_id: 'p', title: 'Dig', project_id: 'beds' });
  r.edit('task', 'mow', { space_id: 'p', title: 'Mow', interest_id: 'garden' });
  r.edit('task', 'both', { space_id: 'p', title: 'Seeds', interest_id: 'garden' });
  addArea(r, 'task', 'both', 'trips');
  r.edit('habit', 'water', { space_id: 'p', name: 'Water', interest_id: 'garden' });
  return r;
}

const topic = (r: Replica, id: string) => topicAreas(r.projects.get(id)!, r).map((a) => a.id);
const task = (r: Replica, id: string) => taskAreas(r.tasks.get(id)!, r).map((a) => a.id);
/** Everything the screens show, to compare before and after an undo. */
const shown = (r: Replica) => ({
  topics: [...r.projects.values()].filter((p) => !p.deleted).map((p) => [p.id, p.position, topic(r, p.id)]),
  tasks: [...r.tasks.values()].filter((t) => !t.deleted).map((t) => [t.id, t.project_id, task(r, t.id)]),
  areas: [...r.interests.values()].filter((i) => !i.deleted).map((i) => i.id),
  habits: [...r.habits.values()].map((h) => h.interest_id),
});

describe('topics', () => {
  it('makes a topic in its areas, and never one with none', () => {
    const r = seed();
    expect(createTopic(r, 'p', 'Fence', [])).toBeNull();
    const id = createTopic(r, 'p', ' Fence ', ['garden', 'home'])!;
    expect(r.projects.get(id)).toMatchObject({ name: 'Fence', interest_id: 'garden', status: 'active' });
    expect(topic(r, id)).toEqual(['garden', 'home']);
    expect(r.projects.get(id)!.position > 'c').toBe(true);
    expect([...r.projects.values()].filter((p) => unsorted(p, r)).map((p) => p.id)).toEqual(['old']);
  });

  it('moves a topic between areas, keeping its others', () => {
    const r = seed();
    const before = shown(r);
    const undo = moveTopic(r, 'shed', 'garden', 'trips');
    expect(topic(r, 'shed')).toEqual(['home', 'trips']);
    undo();
    expect(shown(r)).toEqual(before);
    moveTopic(r, 'shed', 'home', 'trips');
    expect(topic(r, 'shed')).toEqual(['trips', 'garden']);
    // Dropped where it already is, it only leaves the first.
    moveTopic(r, 'shed', 'trips', 'garden');
    expect(topic(r, 'shed')).toEqual(['garden']);
    moveTopic(r, 'old', null, 'home');
    expect(topic(r, 'old')).toEqual(['home']);
    const list = ['shed', 'beds'].map((id) => r.projects.get(id)!);
    moveTopic(r, 'beds', 'garden', 'garden', list, 0);
    expect(r.projects.get('beds')!.position < r.projects.get('shed')!.position).toBe(true);
  });

  it('turns a topic into an area with its work, canvas and links, and back', () => {
    const r = seed();
    place(r, { kind: 'project', id: 'shed' }, 'wood', { x: 10, y: 20, w: 232, h: 0 });
    r.edit('frame', 'f', { canvas_id: canvasId('shed'), name: 'Now', rect: '0,0,300,300', lane: 'todo', deleted: false });
    const link = addLink(r, 'wood', 'dig', 'blocks')!;
    addArea(r, 'task', 'wood', 'trips');
    const before = shown(r);

    const { id, undo } = makeArea(r, r.projects.get('shed')!);
    expect(r.interests.get(id)).toMatchObject({ name: 'Shed', notes: 'Oak', state: 'active', color: 'home-color' });
    expect(r.projects.get('shed')!.deleted).toBe(true);
    // An area added by hand stays; the topic's own don't come along.
    expect(task(r, 'wood')).toEqual([id, 'trips']);
    expect(task(r, 'roof')).toEqual([id]);
    expect(cardsOn(r, canvasId(id)).map((c) => [c.task.id, c.rect.x, c.rect.y])).toEqual([['wood', 10, 20]]);
    expect(framesOn(r, canvasId(id)).map((f) => [f.frame.name, f.frame.lane])).toEqual([['Now', 'todo']]);
    expect(r.links.get(link)!.deleted).toBe(false);

    undo();
    expect(shown(r)).toEqual(before);
    expect(cardsOn(r, canvasId('shed')).map((c) => c.task.id)).toEqual(['wood']);
  });

  it('says what an area holds alone and what stays in another', () => {
    const r = seed();
    const held = heldBy(r, r.interests.get('garden')!);
    expect(held.topics.map((p) => p.id)).toEqual(['beds']);
    expect(held.shared.map((p) => p.id)).toEqual(['shed']);
    expect(held.work.map((t) => t.id)).toEqual(['mow']);
    expect(held.sharedWork.map((t) => t.id)).toEqual(['both']);
    addArea(r, 'task', 'mow', 'trips');
    const now = heldBy(r, r.interests.get('garden')!);
    expect([now.work, now.sharedWork].map((w) => w.map((t) => t.id))).toEqual([[], ['mow', 'both']]);
  });

  it('deletes an area, moving what has no other to the one picked', () => {
    const r = seed();
    const before = shown(r);
    const undo = deleteArea(r, r.interests.get('garden')!, 'trips');
    expect([topic(r, 'beds'), topic(r, 'shed')]).toEqual([['trips'], ['home']]);
    expect([task(r, 'mow'), task(r, 'both'), task(r, 'dig')]).toEqual([['trips'], ['trips'], ['trips']]);
    expect(r.habits.get('water')!.interest_id).toBe('trips');
    undo();
    expect(shown(r)).toEqual(before);
  });

  it('deletes what has no other area with it when asked, and only that', () => {
    const r = seed();
    const before = shown(r);
    const undo = deleteArea(r, r.interests.get('garden')!, null);
    const gone = [...r.tasks.values()].filter((t) => t.deleted).map((t) => t.id);
    expect(gone).toEqual(['dig', 'mow']);
    expect(r.projects.get('beds')!.deleted).toBe(true);
    expect(topic(r, 'shed')).toEqual(['home']);
    expect(r.habits.get('water')!.interest_id).toBeNull();
    undo();
    expect(shown(r)).toEqual(before);
  });

  it('puts a set of edits back, and takes away the rows they made', () => {
    const r = seed();
    const undo = r.withUndo(() => {
      setAreas(r, 'task', 'mow', ['garden', 'home']);
      r.create('label', { space_id: 'p', name: 'new' });
    });
    expect(task(r, 'mow')).toEqual(['garden', 'home']);
    undo();
    expect(task(r, 'mow')).toEqual(['garden']);
    expect([...r.labels.values()].every((l) => l.deleted)).toBe(true);
  });
});
