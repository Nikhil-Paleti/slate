import { describe, expect, it } from 'vitest';
import {
  createSpace,
  editSpace,
  hoursText,
  spaceFacts,
  spaceIdOf,
  setSpaceState,
  sortedSpaces,
  WEEK_MS,
} from './spaces';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { blank, type Space } from './types';

const H = 60 * 60 * 1000;
const NOW = Date.UTC(2026, 11, 12, 12);

function setup() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  const space = (id: string, name: string, state: Space['state'], position = id) =>
    r.spaces.set(id, { ...blank('space', id), name, state, position, created: NOW - 30 * 24 * H });
  space('k', 'Kernels', 'active');
  space('rl', 'RL', 'active');
  space('rust', 'Rust', 'someday');
  r.topics.set('gemm', {
    ...blank('topic', 'gemm'),
    space_id: 'k',
    name: 'CuTe GEMM',
    status: 'active',
    position: 'a',
  });
  r.topics.set('prof', {
    ...blank('topic', 'prof'),
    space_id: 'k',
    name: 'Profile',
    status: 'done',
    position: 'b',
  });
  const task = (id: string, fields: object) => r.tasks.set(id, { ...blank('task', id), status: 'todo', ...fields });
  // In a topic: follows the topic's space even with its own set.
  task('t1', { topic_id: 'gemm', space_id: 'rl', status: 'todo', position: 'b', title: 'Tile' });
  task('t2', { topic_id: 'gemm', status: 'in_progress', position: 'c', title: 'Layouts' });
  task('t3', { space_id: 'k', status: 'backlog', title: 'Read FA3' });
  task('t4', { space_id: 'k', status: 'done', completed: NOW - 2 * H, title: 'Old' });
  r.habits.set('h', { ...blank('habit', 'h'), space_id: 'k', name: 'Read a paper' });
  const entry = (id: string, task_id: string, start: number, hours: number) =>
    r.timeentries.set(id, { ...blank('timeentry', id), task_id, started_at: start, ended_at: start + hours * H });
  entry('e1', 't2', NOW - 5 * H, 2);
  entry('e2', 't3', NOW - 2 * 24 * H, 1);
  entry('e3', 't2', NOW - WEEK_MS - H, 3);
  return r;
}

function facts(r: Replica) {
  return spaceFacts(
    {
      topics: r.topics,
      spaces: r.spaces,
      moreSpaces: r.moreSpaces,
      tasks: r.tasks.values(),
      habits: r.habits.values(),
      checkins: r.checkins.values(),
      timeentries: r.timeentries.values(),
    },
    sortedSpaces(r.spaces.values()),
    NOW,
  );
}

describe('spaces', () => {
  it('reads a task in a live topic under the topic, and loose ones under their own', () => {
    const r = setup();
    expect(spaceIdOf(r.tasks.get('t1')!, r)).toBe('k');
    expect(spaceIdOf(r.tasks.get('t3')!, r)).toBe('k');
    r.topics.set('gemm', { ...r.topics.get('gemm')!, deleted: true });
    expect(spaceIdOf(r.tasks.get('t1')!, r)).toBe('rl');
  });

  it('gathers topics, tasks, habits, the next step and the week', () => {
    const k = facts(setup()).get('k')!;
    expect(k.topics.map((p) => p.id)).toEqual(['gemm', 'prof']);
    expect(k.openTasks).toBe(3);
    expect(k.doneTasks).toBe(1);
    expect(k.next?.id).toBe('t2');
    expect(k.loose.map((t) => t.id)).toEqual(['t3']);
    expect(k.habits.map((h) => h.id)).toEqual(['h']);
    expect(k.weekMs).toBe(3 * H);
    expect(k.weeks.slice(-2)).toEqual([3 * H, 3 * H]);
    expect(k.totalMs).toBe(6 * H);
    expect(k.quietDays).toBeNull();
  });

  it('counts no note as work', () => {
    const r = setup();
    r.tasks.set('n1', { ...blank('task', 'n1'), space_id: 'k', status: null, title: 'Paper list' });
    const k = facts(r).get('k')!;
    expect(k.openTasks).toBe(3);
    expect(k.loose.map((t) => t.id)).toEqual(['t3']);
    expect(k.next?.id).toBe('t2');
  });

  it('says when an active space has been quiet a week', () => {
    const rl = facts(setup()).get('rl')!;
    expect(rl.quietDays).toBe(30);
  });

  it('makes as many active as he asks for: no cap', () => {
    const r = setup();
    const all = () => r.spaces.values();
    expect(createSpace(r, all(), 'Self-hosting', '', true)?.state).toBe('active');
    expect(createSpace(r, all(), 'Pickleball', '', true)?.state).toBe('active');
    const bazel = createSpace(r, all(), '  Bazel ', ' Our build ', true)!;
    expect(bazel.state).toBe('active');
    expect(r.spaces.get(bazel.id)).toMatchObject({ name: 'Bazel', why: 'Our build' });
    expect(createSpace(r, all(), 'Piano')?.state).toBe('someday');
    setSpaceState(r, r.spaces.get('rust')!, 'active');
    expect(r.spaces.get('rust')!.state).toBe('active');
    expect([...all()].filter((i) => !i.deleted && i.state === 'active').length).toBe(6);
    expect(sortedSpaces(all()).at(-1)?.state).toBe('someday');
    expect(createSpace(r, all(), '   ')).toBeNull();
  });

  it('edits only what changed and keeps a name', () => {
    const r = setup();
    const before = r.outbox.length;
    editSpace(r, r.spaces.get('k')!, { name: ' ', why: 'Faster inference ' });
    expect(r.spaces.get('k')).toMatchObject({ name: 'Kernels', why: 'Faster inference' });
    expect(r.outbox.length - before).toBe(1);
  });

  it('writes hours the way the cards do', () => {
    expect([0, 45 * 60_000, 3 * H, 3 * H + 20 * 60_000].map(hoursText)).toEqual(['0h', '45m', '3h', '3h 20m']);
  });
});
