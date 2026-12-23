import { describe, expect, it } from 'vitest';
import { addSpace, setSpaces, taskSpaces, topicSpaces } from './space-items';
import { canvasId, cardsOn, framesOn, place } from './canvas';
import { addLink } from './links';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { createTopic, deleteSpace, heldBy, makeSpace, moveTopic, restoreSpace, unsorted } from './topics';

/** Home, Garden and Trips; Shed in Home and Garden, Beds in Garden alone. */
function seed() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  for (const [id, position] of [['home', 'a'], ['garden', 'b'], ['trips', 'c']] as const) {
    r.edit('space', id, { name: id, state: 'active', position, color: `${id}-color` });
  }
  r.edit('topic', 'shed', { name: 'Shed', space_id: 'home', description: 'Oak', position: 'a' });
  addSpace(r, 'topic', 'shed', 'garden');
  r.edit('topic', 'beds', { name: 'Beds', space_id: 'garden', position: 'b' });
  r.edit('topic', 'old', { name: 'Old', position: 'c' });
  r.edit('task', 'wood', { title: 'Buy wood', topic_id: 'shed', status: 'todo' });
  r.edit('task', 'roof', { title: 'Roof', topic_id: 'shed', status: null });
  r.edit('task', 'dig', { title: 'Dig', topic_id: 'beds', status: 'todo' });
  r.edit('task', 'mow', { title: 'Mow', space_id: 'garden', status: 'todo' });
  r.edit('task', 'both', { title: 'Seeds', space_id: 'garden', status: 'todo' });
  addSpace(r, 'task', 'both', 'trips');
  r.edit('habit', 'water', { name: 'Water', space_id: 'garden' });
  return r;
}

const topic = (r: Replica, id: string) => topicSpaces(r.topics.get(id)!, r).map((a) => a.id);
const task = (r: Replica, id: string) => taskSpaces(r.tasks.get(id)!, r).map((a) => a.id);
/** Everything the screens show, to compare before and after an undo. */
const shown = (r: Replica) => ({
  topics: [...r.topics.values()].filter((p) => !p.deleted).map((p) => [p.id, p.position, topic(r, p.id)]),
  tasks: [...r.tasks.values()].filter((t) => !t.deleted).map((t) => [t.id, t.topic_id, task(r, t.id)]),
  spaces: [...r.spaces.values()].filter((i) => !i.deleted).map((i) => i.id),
  habits: [...r.habits.values()].map((h) => h.space_id),
});

describe('topics', () => {
  it('makes a topic in its spaces, and never one with none', () => {
    const r = seed();
    expect(createTopic(r, 'Fence', [])).toBeNull();
    const id = createTopic(r, ' Fence ', ['garden', 'home'])!;
    expect(r.topics.get(id)).toMatchObject({ name: 'Fence', space_id: 'garden', status: 'active' });
    expect(topic(r, id)).toEqual(['garden', 'home']);
    expect(r.topics.get(id)!.position > 'c').toBe(true);
    expect([...r.topics.values()].filter((p) => unsorted(p, r)).map((p) => p.id)).toEqual(['old']);
  });

  it('moves a topic between spaces, keeping its others', () => {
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
    const list = ['shed', 'beds'].map((id) => r.topics.get(id)!);
    moveTopic(r, 'beds', 'garden', 'garden', list, 0);
    expect(r.topics.get('beds')!.position < r.topics.get('shed')!.position).toBe(true);
  });

  it('turns a topic into a space with its work, canvas and links, and back', () => {
    const r = seed();
    place(r, { kind: 'topic', id: 'shed' }, 'wood', { x: 10, y: 20, w: 232, h: 0 });
    r.edit('frame', 'f', { canvas_id: canvasId('shed'), name: 'Now', rect: '0,0,300,300', lane: 'todo', deleted: false });
    const link = addLink(r, 'wood', 'dig', 'blocks')!;
    addSpace(r, 'task', 'wood', 'trips');
    const before = shown(r);

    const { id, undo } = makeSpace(r, r.topics.get('shed')!);
    expect(r.spaces.get(id)).toMatchObject({ name: 'Shed', notes: 'Oak', state: 'active', color: 'home-color' });
    expect(r.topics.get('shed')!.deleted).toBe(true);
    // A space added by hand stays; the topic's own don't come along.
    expect(task(r, 'wood')).toEqual([id, 'trips']);
    expect(task(r, 'roof')).toEqual([id]);
    expect(cardsOn(r, canvasId(id)).map((c) => [c.task.id, c.rect.x, c.rect.y])).toEqual([['wood', 10, 20]]);
    expect(framesOn(r, canvasId(id)).map((f) => [f.frame.name, f.frame.lane])).toEqual([['Now', 'todo']]);
    expect(r.links.get(link)!.deleted).toBe(false);

    undo();
    expect(shown(r)).toEqual(before);
    expect(cardsOn(r, canvasId('shed')).map((c) => c.task.id)).toEqual(['wood']);
  });

  it('says what a space holds alone and what stays in another', () => {
    const r = seed();
    const held = heldBy(r, r.spaces.get('garden')!);
    expect(held.topics.map((p) => p.id)).toEqual(['beds']);
    expect(held.shared.map((p) => p.id)).toEqual(['shed']);
    expect(held.work.map((t) => t.id)).toEqual(['mow']);
    expect(held.sharedWork.map((t) => t.id)).toEqual(['both']);
    addSpace(r, 'task', 'mow', 'trips');
    const now = heldBy(r, r.spaces.get('garden')!);
    expect([now.work, now.sharedWork].map((w) => w.map((t) => t.id))).toEqual([[], ['mow', 'both']]);
  });

  it('deletes a space, moving what has no other to the one picked', () => {
    const r = seed();
    const before = shown(r);
    const undo = deleteSpace(r, r.spaces.get('garden')!, 'trips');
    expect([topic(r, 'beds'), topic(r, 'shed')]).toEqual([['trips'], ['home']]);
    expect([task(r, 'mow'), task(r, 'both'), task(r, 'dig')]).toEqual([['trips'], ['trips'], ['trips']]);
    expect(r.habits.get('water')!.space_id).toBe('trips');
    undo();
    expect(shown(r)).toEqual(before);
  });

  it('deletes what has no other space with it when asked, and only that', () => {
    const r = seed();
    const before = shown(r);
    const undo = deleteSpace(r, r.spaces.get('garden')!, null);
    const gone = [...r.tasks.values()].filter((t) => t.deleted).map((t) => t.id);
    expect(gone).toEqual(['dig', 'mow']);
    expect(r.topics.get('beds')!.deleted).toBe(true);
    expect(topic(r, 'shed')).toEqual(['home']);
    expect(r.habits.get('water')!.space_id).toBeNull();
    undo();
    expect(shown(r)).toEqual(before);
  });

  it('never loses work that has another home, or a deleted topic', () => {
    const r = seed();
    addSpace(r, 'task', 'dig', 'trips');
    r.edit('topic', 'shed', { deleted: true });
    r.edit('task', 'roof', { space_id: 'garden' });
    expect(heldBy(r, r.spaces.get('garden')!).work.map((t) => t.id)).toContain('roof');
    deleteSpace(r, r.spaces.get('garden')!, null);
    expect(r.tasks.get('dig')).toMatchObject({ deleted: false, topic_id: null });
    expect(task(r, 'dig')).toEqual(['trips']);
    expect(r.tasks.get('roof')!.deleted).toBe(true);
  });

  it('undoes a delete later, from what the space kept', () => {
    for (const to of ['trips', 'home', null]) {
      const r = seed();
      addSpace(r, 'task', 'dig', 'home');
      place(r, { kind: 'space', id: 'garden' }, 'mow', { x: 10, y: 20, w: 232, h: 0 });
      place(r, { kind: 'space', id: 'garden' }, 'both', { x: 10, y: 90, w: 232, h: 0 });
      const cards = () => ['garden', 'home', 'trips'].map((id) => cardsOn(r, canvasId(id)).map((c) => c.task.id));
      const before = [shown(r), cards()];
      deleteSpace(r, r.spaces.get('garden')!, to);
      expect(r.spaces.get('garden')!.removed).not.toBeNull();
      if (to) place(r, { kind: 'space', id: to }, 'mow', { x: 0, y: 0, w: 232, h: 0 });
      restoreSpace(r, 'garden');
      expect([shown(r), cards()]).toEqual(before);
      expect(r.spaces.get('garden')!.removed).toBeNull();
      restoreSpace(r, 'garden');
      expect(shown(r)).toEqual(before[0]);
    }
  });

  it('leaves work that was moved or edited since a delete as it is', () => {
    const r = seed();
    const undo = deleteSpace(r, r.spaces.get('garden')!, 'trips');
    setSpaces(r, 'task', 'mow', ['home']);
    setSpaces(r, 'topic', 'beds', ['home']);
    r.edit('task', 'both', { title: 'Seeds and bulbs', status: 'done' });
    undo();
    expect([task(r, 'mow'), topic(r, 'beds'), topic(r, 'shed')]).toEqual([['home'], ['home'], ['home', 'garden']]);
    expect(r.tasks.get('both')).toMatchObject({ title: 'Seeds and bulbs', status: 'done' });
    expect(task(r, 'both')).toEqual(['garden', 'trips']);
  });

  it('keeps work deleted that was brought back and deleted again', () => {
    const r = seed();
    r.edit('topic', 'shed', { deleted: true });
    r.edit('task', 'roof', { space_id: 'garden' });
    deleteSpace(r, r.spaces.get('garden')!, 'trips');
    // Its topic comes back and takes it.
    r.edit('topic', 'shed', { deleted: false });
    r.edit('task', 'mow', { deleted: true });
    restoreSpace(r, 'garden');
    expect(task(r, 'roof')).toEqual(['home', 'garden']);
    expect(r.tasks.get('mow')!.deleted).toBe(true);

    deleteSpace(r, r.spaces.get('garden')!, null);
    r.edit('task', 'dig', { deleted: false });
    r.edit('task', 'dig', { deleted: true });
    restoreSpace(r, 'garden');
    expect(r.tasks.get('dig')!.deleted).toBe(true);
    expect(r.topics.get('beds')!.deleted).toBe(false);
  });

  it('puts a set of edits back, and takes away the rows they made', () => {
    const r = seed();
    const undo = r.withUndo(() => {
      setSpaces(r, 'task', 'mow', ['garden', 'home']);
      r.create('label', { name: 'new' });
    });
    expect(task(r, 'mow')).toEqual(['garden', 'home']);
    undo();
    expect(task(r, 'mow')).toEqual(['garden']);
    expect([...r.labels.values()].every((l) => l.deleted)).toBe(true);
  });
});
