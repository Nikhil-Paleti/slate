import { describe, expect, it } from 'vitest';
import { taskArchived } from './archive';
import { closeSpace, closeTopic, reopenSpace, reopenHome, reopenTopic, topicClosed, topicClosedAt } from './closing';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

/** Shed in Home and Garden, Attic in Home alone; an open task in each. */
function seed(): Replica {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  for (const id of ['home', 'garden']) r.edit('space', id, { name: id, state: 'active', deleted: false, position: id });
  r.edit('topic', 'shed', { name: 'Shed', space_id: 'home', status: 'paused' });
  r.edit('spaceitem', 'x', { space_id: 'garden', topic_id: 'shed', deleted: false });
  r.edit('topic', 'attic', { name: 'Attic', space_id: 'home', status: 'active' });
  for (const p of ['shed', 'attic']) r.edit('task', `t-${p}`, { topic_id: p, title: p, status: 'todo' });
  return r;
}
const topic = (r: Replica, id: string) => r.topics.get(id)!;
const space = (r: Replica, id: string) => r.spaces.get(id)!;
const hidden = (r: Replica, id: string) => taskArchived(r.tasks.get(`t-${id}`)!, r);

describe('closing a topic', () => {
  it('puts it away in every space with its tasks as they are, and Undo puts back its status', () => {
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
    r.edit('topic', 'shed', { status: 'canceled' });
    closeTopic(r, topic(r, 'shed'), 5000);
    expect(topic(r, 'shed').status).toBe('canceled');
  });

  it('reopens it, however it was closed', () => {
    for (const was of [{ status: 'done', archived_at: 5000 }, { status: 'done' }, { archived_at: 5000 }] as const) {
      const r = seed();
      r.edit('topic', 'attic', was);
      expect(topicClosed(topic(r, 'attic'), r)).toBe(true);
      const { space: opened, undo } = reopenTopic(r, topic(r, 'attic'));
      expect(opened).toBeNull();
      expect(topicClosed(topic(r, 'attic'), r)).toBe(false);
      expect(topic(r, 'attic').status).toBe('active');
      expect(hidden(r, 'attic')).toBe(false);
      undo();
      expect(topic(r, 'attic')).toMatchObject(was);
    }
  });
});

describe('closing a space', () => {
  it('takes along what is in no other open one, and brings it back', () => {
    const r = seed();
    closeSpace(r, space(r, 'home'));
    expect([hidden(r, 'shed'), hidden(r, 'attic')]).toEqual([false, true]);
    expect(topicClosed(topic(r, 'attic'), r)).toBe(true);
    // It went with the space, so it has no day of its own.
    expect(topicClosedAt(topic(r, 'attic'))).toBeNull();
    const undo = reopenSpace(r, space(r, 'home'));
    expect([hidden(r, 'shed'), hidden(r, 'attic')]).toEqual([false, false]);
    undo();
    expect(space(r, 'home').state).toBe('archived');
  });

  it('leaves a topic closed on its own closed when the space is back', () => {
    const r = seed();
    closeTopic(r, topic(r, 'attic'));
    closeSpace(r, space(r, 'home'));
    reopenSpace(r, space(r, 'home'));
    expect(topicClosed(topic(r, 'attic'), r)).toBe(true);
  });

  it('opens a topic’s main space with it when all its spaces are closed, and no other', () => {
    const r = seed();
    closeSpace(r, space(r, 'home'));
    closeSpace(r, space(r, 'garden'));
    const { space: opened, undo } = reopenTopic(r, topic(r, 'shed'));
    expect(opened?.id).toBe('home');
    expect([space(r, 'home').state, space(r, 'garden').state]).toEqual(['active', 'archived']);
    expect(topic(r, 'shed').status).toBe('paused');
    undo();
    expect(space(r, 'home').state).toBe('archived');
  });
});

describe('a new task in a closed topic or space', () => {
  const add = (r: Replica, fields: Record<string, unknown>) => {
    const id = r.create('task', { title: 'More', status: 'todo', ...fields });
    return reopenHome(r, r.tasks.get(id)!);
  };

  it('reopens the topic, and its main space when all are closed', () => {
    const r = seed();
    expect(add(r, { topic_id: 'shed' }).names).toEqual([]);
    closeTopic(r, topic(r, 'shed'));
    closeSpace(r, space(r, 'home'));
    expect(add(r, { topic_id: 'shed' }).names).toEqual(['Shed']);
    closeSpace(r, space(r, 'garden'));
    const { names, undo } = add(r, { topic_id: 'shed' });
    expect(names).toEqual(['home']);
    undo();
    expect(space(r, 'home').state).toBe('archived');
  });

  it('reopens a space for a task right in it', () => {
    const r = seed();
    closeSpace(r, space(r, 'garden'));
    expect(add(r, { space_id: 'garden' }).names).toEqual(['garden']);
    expect(space(r, 'garden').state).toBe('active');
  });

  it('leaves it closed for a note, or for work already done', () => {
    const r = seed();
    closeTopic(r, topic(r, 'shed'));
    expect(add(r, { topic_id: 'shed', kind: 'note' }).names).toEqual([]);
    expect(add(r, { topic_id: 'shed', status: 'done' }).names).toEqual([]);
    expect(topicClosed(topic(r, 'shed'), r)).toBe(true);
  });
});
