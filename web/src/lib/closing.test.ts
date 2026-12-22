import { describe, expect, it } from 'vitest';
import { taskArchived } from './archive';
import { closeArea, closeTopic, reopenArea, reopenHome, reopenTopic, topicClosed, topicClosedAt } from './closing';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

/** Shed in Home and Garden, Attic in Home alone; an open task in each. */
function seed(): Replica {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  for (const id of ['home', 'garden']) r.edit('interest', id, { name: id, state: 'active', deleted: false, position: id });
  r.edit('project', 'shed', { space_id: 's', name: 'Shed', interest_id: 'home', status: 'paused' });
  r.edit('areaitem', 'x', { interest_id: 'garden', project_id: 'shed', deleted: false });
  r.edit('project', 'attic', { space_id: 's', name: 'Attic', interest_id: 'home', status: 'active' });
  for (const p of ['shed', 'attic']) r.edit('task', `t-${p}`, { space_id: 's', project_id: p, title: p, status: 'todo' });
  return r;
}
const topic = (r: Replica, id: string) => r.projects.get(id)!;
const area = (r: Replica, id: string) => r.interests.get(id)!;
const hidden = (r: Replica, id: string) => taskArchived(r.tasks.get(`t-${id}`)!, r);

describe('closing a topic', () => {
  it('puts it away in every area with its tasks as they are, and Undo puts back its status', () => {
    const r = seed();
    const undo = closeTopic(r, topic(r, 'shed'), 5000);
    expect(topic(r, 'shed')).toMatchObject({ status: 'done', archived_at: 5000 });
    expect(topicClosed(topic(r, 'shed'), r)).toBe(true);
    expect(topicClosedAt(topic(r, 'shed'))).toBe(5000);
    expect(hidden(r, 'shed')).toBe(true);
    expect(r.tasks.get('t-shed')!.status).toBe('todo');
    undo();
    expect(topic(r, 'shed')).toMatchObject({ status: 'paused', archived_at: null });
  });

  it('keeps a canceled one canceled', () => {
    const r = seed();
    r.edit('project', 'shed', { status: 'canceled' });
    closeTopic(r, topic(r, 'shed'), 5000);
    expect(topic(r, 'shed').status).toBe('canceled');
  });

  it('reopens it, however it was closed', () => {
    for (const was of [{ status: 'done', archived_at: 5000 }, { status: 'done' }, { archived_at: 5000 }] as const) {
      const r = seed();
      r.edit('project', 'attic', was);
      expect(topicClosed(topic(r, 'attic'), r)).toBe(true);
      const { area: opened, undo } = reopenTopic(r, topic(r, 'attic'));
      expect(opened).toBeNull();
      expect(topicClosed(topic(r, 'attic'), r)).toBe(false);
      expect(topic(r, 'attic').status).toBe('active');
      expect(hidden(r, 'attic')).toBe(false);
      undo();
      expect(topic(r, 'attic')).toMatchObject(was);
    }
  });
});

describe('closing an area', () => {
  it('takes along what is in no other open one, and brings it back', () => {
    const r = seed();
    closeArea(r, area(r, 'home'));
    expect([hidden(r, 'shed'), hidden(r, 'attic')]).toEqual([false, true]);
    expect(topicClosed(topic(r, 'attic'), r)).toBe(true);
    // It went with the area, so it has no day of its own.
    expect(topicClosedAt(topic(r, 'attic'))).toBeNull();
    const undo = reopenArea(r, area(r, 'home'));
    expect([hidden(r, 'shed'), hidden(r, 'attic')]).toEqual([false, false]);
    undo();
    expect(area(r, 'home').state).toBe('archived');
  });

  it('leaves a topic closed on its own closed when the area is back', () => {
    const r = seed();
    closeTopic(r, topic(r, 'attic'));
    closeArea(r, area(r, 'home'));
    reopenArea(r, area(r, 'home'));
    expect(topicClosed(topic(r, 'attic'), r)).toBe(true);
  });

  it('opens a topic’s main area with it when all its areas are closed, and no other', () => {
    const r = seed();
    closeArea(r, area(r, 'home'));
    closeArea(r, area(r, 'garden'));
    const { area: opened, undo } = reopenTopic(r, topic(r, 'shed'));
    expect(opened?.id).toBe('home');
    expect([area(r, 'home').state, area(r, 'garden').state]).toEqual(['active', 'archived']);
    expect(topic(r, 'shed').status).toBe('paused');
    undo();
    expect(area(r, 'home').state).toBe('archived');
  });
});

describe('a new task in a closed topic or area', () => {
  const add = (r: Replica, fields: Record<string, unknown>) => {
    const id = r.create('task', { space_id: 's', title: 'More', status: 'todo', ...fields });
    return reopenHome(r, r.tasks.get(id)!);
  };

  it('reopens the topic, and its main area when all are closed', () => {
    const r = seed();
    expect(add(r, { project_id: 'shed' }).names).toEqual([]);
    closeTopic(r, topic(r, 'shed'));
    closeArea(r, area(r, 'home'));
    expect(add(r, { project_id: 'shed' }).names).toEqual(['Shed']);
    closeArea(r, area(r, 'garden'));
    const { names, undo } = add(r, { project_id: 'shed' });
    expect(names).toEqual(['home']);
    undo();
    expect(area(r, 'home').state).toBe('archived');
  });

  it('reopens an area for a task right in it', () => {
    const r = seed();
    closeArea(r, area(r, 'garden'));
    expect(add(r, { interest_id: 'garden' }).names).toEqual(['garden']);
    expect(area(r, 'garden').state).toBe('active');
  });

  it('leaves it closed for a note, or for work already done', () => {
    const r = seed();
    closeTopic(r, topic(r, 'shed'));
    expect(add(r, { project_id: 'shed', kind: 'note' }).names).toEqual([]);
    expect(add(r, { project_id: 'shed', status: 'done' }).names).toEqual([]);
    expect(topicClosed(topic(r, 'shed'), r)).toBe(true);
  });
});
