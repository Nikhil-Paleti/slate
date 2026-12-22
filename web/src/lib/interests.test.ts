import { describe, expect, it } from 'vitest';
import {
  createInterest,
  budgetIn,
  budgetTotal,
  editInterest,
  hoursText,
  interestFacts,
  interestIdOf,
  setBudget,
  setInterestState,
  sortedInterests,
  WEEK_MS,
} from './interests';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { blank, type Interest } from './types';

const H = 60 * 60 * 1000;
const NOW = Date.UTC(2026, 11, 12, 12);

function setup() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  const sp = (id: string, key: string) => r.spaces.set(id, { ...blank('space', id), name: key, key });
  sp('w', 'WRK');
  sp('p', 'PER');
  const interest = (id: string, name: string, state: Interest['state'], position = id) =>
    r.interests.set(id, { ...blank('interest', id), name, state, position, created: NOW - 30 * 24 * H });
  interest('k', 'Kernels', 'active');
  interest('rl', 'RL', 'active');
  interest('rust', 'Rust', 'someday');
  r.projects.set('gemm', {
    ...blank('project', 'gemm'),
    space_id: 'p',
    interest_id: 'k',
    name: 'CuTe GEMM',
    status: 'active',
    position: 'a',
  });
  r.projects.set('prof', {
    ...blank('project', 'prof'),
    space_id: 'w',
    interest_id: 'k',
    name: 'Profile',
    status: 'done',
    position: 'b',
  });
  const task = (id: string, fields: object) => r.tasks.set(id, { ...blank('task', id), ...fields });
  // In a project: follows the project's interest even with its own set.
  task('t1', { space_id: 'p', project_id: 'gemm', interest_id: 'rl', status: 'todo', position: 'b', title: 'Tile' });
  task('t2', { space_id: 'p', project_id: 'gemm', status: 'in_progress', position: 'c', title: 'Layouts' });
  task('t3', { space_id: 'w', interest_id: 'k', status: 'backlog', title: 'Read FA3' });
  task('t4', { space_id: 'w', interest_id: 'k', status: 'done', completed: NOW - 2 * H, title: 'Old' });
  r.habits.set('h', { ...blank('habit', 'h'), space_id: 'p', interest_id: 'k', name: 'Read a paper' });
  const entry = (id: string, task_id: string, start: number, hours: number) =>
    r.timeentries.set(id, { ...blank('timeentry', id), task_id, started_at: start, ended_at: start + hours * H });
  entry('e1', 't2', NOW - 5 * H, 2);
  entry('e2', 't3', NOW - 2 * 24 * H, 1);
  entry('e3', 't2', NOW - WEEK_MS - H, 3);
  return r;
}

function facts(r: Replica, space: 'all' | string = 'all') {
  return interestFacts(
    {
      projects: r.projects,
      interests: r.interests,
      moreAreas: r.moreAreas,
      tasks: r.tasks.values(),
      habits: r.habits.values(),
      checkins: r.checkins.values(),
      timeentries: r.timeentries.values(),
    },
    sortedInterests(r.interests.values()),
    space,
    NOW,
  );
}

describe('interests', () => {
  it('reads a task in a live project under the project, and loose ones under their own', () => {
    const r = setup();
    expect(interestIdOf(r.tasks.get('t1')!, r)).toBe('k');
    expect(interestIdOf(r.tasks.get('t3')!, r)).toBe('k');
    r.projects.set('gemm', { ...r.projects.get('gemm')!, deleted: true });
    expect(interestIdOf(r.tasks.get('t1')!, r)).toBe('rl');
  });

  it('gathers projects, tasks, habits, the next step and the week', () => {
    const k = facts(setup()).get('k')!;
    expect(k.spaces.sort()).toEqual(['p', 'w']);
    expect(k.projects.map((p) => p.id)).toEqual(['gemm', 'prof']);
    expect(k.openTasks).toBe(3);
    expect(k.doneTasks).toBe(1);
    expect(k.next?.id).toBe('t2');
    expect(k.loose.map((t) => t.id)).toEqual(['t3']);
    expect(k.habits.map((h) => h.id)).toEqual(['h']);
    expect(k.weekMs).toBe(3 * H);
    expect(k.weekBySpace.get('p')).toBe(2 * H);
    expect(k.weeks.slice(-2)).toEqual([3 * H, 3 * H]);
    expect(k.totalMs).toBe(6 * H);
    expect(k.quietDays).toBeNull();
  });

  it('counts no note as work, though a note brings its interest into its space', () => {
    const r = setup();
    r.tasks.set('n1', { ...blank('task', 'n1'), space_id: 'x', interest_id: 'k', kind: 'note', title: 'Paper list' });
    const k = facts(r).get('k')!;
    expect(k.spaces.sort()).toEqual(['p', 'w', 'x']);
    expect(k.openTasks).toBe(3);
    expect(k.loose.map((t) => t.id)).toEqual(['t3']);
    expect(k.next?.id).toBe('t2');
  });

  it('shows one side of an interest in a space', () => {
    const k = facts(setup(), 'w').get('k')!;
    expect(k.projects.map((p) => p.id)).toEqual(['prof']);
    expect(k.next?.id).toBe('t3');
    expect(k.habits).toEqual([]);
    expect(k.weekMs).toBe(H);
    expect(k.spaces.sort()).toEqual(['p', 'w']);
  });

  it('says when an active interest has been quiet a week', () => {
    const rl = facts(setup()).get('rl')!;
    expect(rl.quietDays).toBe(30);
  });

  it('makes as many active as he asks for: no cap', () => {
    const r = setup();
    const all = () => r.interests.values();
    expect(createInterest(r, all(), 'Self-hosting', '', true)?.state).toBe('active');
    expect(createInterest(r, all(), 'Pickleball', '', true)?.state).toBe('active');
    const bazel = createInterest(r, all(), '  Bazel ', ' Our build ', true)!;
    expect(bazel.state).toBe('active');
    expect(r.interests.get(bazel.id)).toMatchObject({ name: 'Bazel', why: 'Our build' });
    expect(createInterest(r, all(), 'Piano')?.state).toBe('someday');
    setInterestState(r, r.interests.get('rust')!, 'active');
    expect(r.interests.get('rust')!.state).toBe('active');
    expect([...all()].filter((i) => !i.deleted && i.state === 'active').length).toBe(6);
    expect(sortedInterests(all()).at(-1)?.state).toBe('someday');
    expect(createInterest(r, all(), '   ')).toBeNull();
  });

  it('edits only what changed and keeps a name', () => {
    const r = setup();
    const before = r.outbox.length;
    editInterest(r, r.interests.get('k')!, { name: ' ', why: 'Faster inference ' });
    expect(r.interests.get('k')).toMatchObject({ name: 'Kernels', why: 'Faster inference' });
    expect(r.outbox.length - before).toBe(1);
  });

  it('keeps a budget per space the way the server does, and clears it to null', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    r.edit('interest', 'k', { name: 'Kernels' });
    const k = () => r.interests.get('k')!;
    expect(setBudget(r, k(), 'w', 240)).toBe(true);
    expect(setBudget(r, k(), 'p', 60)).toBe(true);
    expect(k().budget).toEqual({ w: 240, p: 60 });
    expect(budgetTotal(k())).toBe(300);
    expect([budgetIn(k(), 'w'), budgetIn(k(), 'all'), budgetIn(k(), 'x')]).toEqual([240 * 60_000, 300 * 60_000, undefined]);
    expect(setBudget(r, k(), 'w', 7 * 24 * 60 + 1)).toBe(false);
    setBudget(r, k(), 'w', 0);
    expect(k().budget).toEqual({ p: 60 });
    setBudget(r, k(), 'p', null);
    expect(k().budget).toBeNull();
    expect(budgetTotal(k())).toBe(0);
  });

  it('writes hours the way the cards do', () => {
    expect([0, 45 * 60_000, 3 * H, 3 * H + 20 * 60_000].map(hoursText)).toEqual(['0h', '45m', '3h', '3h 20m']);
  });
});
