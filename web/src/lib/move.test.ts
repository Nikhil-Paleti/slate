import { describe, expect, it } from 'vitest';
import { moveTask, topicChoices } from './move';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';

function replica() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('topic', 'launch', { name: 'Launch', status: 'active', position: 'a' });
  r.edit('topic', 'old', { name: 'Old', status: 'done', position: 'b' });
  r.edit('topic', 'garden', { name: 'Garden', status: 'active', position: 'c' });
  r.edit('task', 't', { title: 'Ship it', topic_id: 'launch', status: 'todo' });
  return r;
}

describe('the move picker', () => {
  it('lists no topic, then the open ones, and the task’s own even when it’s closed', () => {
    const r = replica();
    const labels = () => topicChoices(r, r.tasks.get('t')!).map((c) => c.label);
    expect(labels()).toEqual(['No topic', 'Launch', 'Garden']);
    r.edit('task', 't', { topic_id: 'old' });
    expect(labels()).toEqual(['No topic', 'Launch', 'Old', 'Garden']);
  });
});

describe('moveTask', () => {
  it('moves to another topic, or out of its own, and says so', () => {
    const r = replica();
    expect(moveTask(r, r.tasks.get('t')!, 'garden')).toBe('Moved to Garden.');
    expect(r.tasks.get('t')!.topic_id).toBe('garden');
    expect(moveTask(r, r.tasks.get('t')!, null)).toBe('Took it out of its topic.');
    expect(r.tasks.get('t')!.topic_id).toBeNull();
  });

  it('does nothing when the task is already there', () => {
    const r = replica();
    expect(moveTask(r, r.tasks.get('t')!, 'launch')).toBeNull();
  });
});
