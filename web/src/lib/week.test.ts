import { describe, expect, it } from 'vitest';
import { addArea } from './areas';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { dayStartMs, overIfActive, weekOf } from './week';

const MIN = 60_000;
// A Wednesday: the week runs Monday the 7th to Sunday the 13th.
const TODAY = '2026-12-09';
const NOW = dayStartMs(TODAY) + 6 * 60 * MIN;

function setup() {
  const r = new Replica(new MemoryStore(), 'web-test0001');
  r.edit('space', 'w', { name: 'Work', key: 'WRK' });
  return r;
}

function time(r: Replica, id: string, task: string, start: number, minutes: number) {
  r.edit('timeentry', id, { task_id: task, started_at: start, ended_at: start + minutes * MIN });
}

// The server's tests (src/capacity.rs), on the device.
describe('a space’s week', () => {
  it('adds tasks, habits and areas', () => {
    const r = setup();
    let w = weekOf(r, 'w', TODAY, NOW);
    expect(w.start).toBe('2026-12-07');
    expect(w.hours).toBeNull();
    expect([w.left, w.over]).toEqual([null, null]);
    expect(w.planned).toBe(0);
    expect(w.factor).toBe(1);

    // Set for this week, in progress, next week, and no estimate.
    r.edit('task', 'a', { space_id: 'w', estimate: 120, status: 'todo', do_on: '2026-12-10' });
    r.edit('task', 'b', { space_id: 'w', estimate: 60, status: 'in_progress' });
    r.edit('task', 'c', { space_id: 'w', estimate: 600, status: 'todo', do_on: '2026-12-15' });
    r.edit('task', 'd', { space_id: 'w', status: 'backlog', do_on: '2026-12-11' });
    // A note set for the week plans nothing.
    r.edit('task', 'n', { space_id: 'w', kind: 'note', estimate: 90, status: 'todo', do_on: '2026-12-10' });
    // Half an hour on b before the week.
    time(r, 'e1', 'b', 1_764_000_000_000, 30);
    // 3 days a week, 45 minutes; and one with no minutes.
    r.edit('habit', 'h', { space_id: 'w', name: 'Kernel', schedule: { per_week: 3 }, minutes: 45 });
    r.edit('habit', 'h2', { space_id: 'w', name: 'Read' });
    // An interest with 4h here, of which habit h fills 2h15.
    r.edit('interest', 'k', { name: 'Kernels', state: 'active', budget: { w: 240 } });
    r.edit('habit', 'h', { interest_id: 'k' });

    w = weekOf(r, 'w', TODAY, NOW);
    expect(w.tasks).toBe(120 + 30);
    expect(w.unestimated).toBe(1);
    expect(w.habits).toBe(135);
    expect(w.habitsWithoutMinutes).toBe(1);
    expect(w.interests).toBe(240 - 135);
    expect(w.planned).toBe(150 + 135 + 105);

    r.edit('space', 'w', { weekly_min: 300 });
    w = weekOf(r, 'w', TODAY, NOW);
    expect(w.over).toBe(90);
    expect(w.left).toBe(0);
  });

  it('counts a task in a topic for the topic’s area, as the server does', () => {
    const r = setup();
    r.edit('interest', 'k', { name: 'Kernels', state: 'active', budget: { w: 240 } });
    r.edit('interest', 'j', { name: 'Jazz', state: 'active', budget: { w: 30 } });
    r.edit('project', 'flash', { space_id: 'w', name: 'Flash attention', interest_id: 'k' });
    // An own interest left from before tasks in projects took the project's.
    r.edit('task', 'a', { space_id: 'w', estimate: 60, status: 'in_progress', project_id: 'flash', interest_id: 'j' });
    const w = weekOf(r, 'w', TODAY, NOW);
    expect(w.interests).toBe(240 - 60 + 30);
  });

  it('says how far an area would put the week past its hours', () => {
    const r = setup();
    r.edit('space', 'w', { weekly_min: 120 });
    r.edit('interest', 'k', { name: 'Kernels', state: 'someday', budget: { w: 240 } });
    r.edit('interest', 'j', { name: 'Jazz', state: 'active' });
    r.edit('project', 'flash', { space_id: 'w', name: 'Flash attention', interest_id: 'k' });
    addArea(r, 'project', 'flash', 'j');
    r.edit('task', 'a', { space_id: 'w', estimate: 60, status: 'in_progress', project_id: 'flash' });
    expect(overIfActive(r, r.interests.get('k')!, TODAY, NOW)).toEqual([{ spaceId: 'w', over: 120, hours: 120 }]);
  });

  it('takes the factor as the median after five done tasks', () => {
    const r = setup();
    // Took 1.0, 1.5, 2.0, 2.0 and 3.0 times the estimate.
    [60, 90, 120, 120, 180].forEach((took, i) => {
      r.edit('task', `t${i}`, { space_id: 'w', estimate: 60, status: 'todo' });
      time(r, `e${i}`, `t${i}`, 1_764_000_000_000 + i * 1_000 * MIN, took);
      if (i < 4) r.edit('task', `t${i}`, { status: 'done' });
    });
    expect(weekOf(r, 'w', TODAY, NOW).factor).toBe(1);
    r.edit('task', 't4', { status: 'done' });
    const w = weekOf(r, 'w', TODAY, NOW);
    expect(w.factor).toBe(2);
    expect(w.factorFrom).toBe(5);
  });

  it('tracks only time inside the week, in this space, a running timer up to now', () => {
    const r = setup();
    r.edit('space', 'p', { name: 'Personal', key: 'PER' });
    r.edit('task', 'a', { space_id: 'w' });
    r.edit('task', 'b', { space_id: 'p' });
    // An hour across the week's start counts its half inside.
    time(r, 'e1', 'a', dayStartMs('2026-12-07') - 30 * MIN, 60);
    time(r, 'e2', 'b', dayStartMs('2026-12-08'), 60);
    r.edit('timeentry', 'e3', { task_id: 'a', started_at: NOW - 20 * MIN, ended_at: null });
    r.edit('timeentry', 'e4', { task_id: 'a', started_at: NOW - 90 * MIN, ended_at: NOW - 60 * MIN, deleted: true });
    expect(weekOf(r, 'w', TODAY, NOW).tracked).toBe(30 + 20);
    expect(weekOf(r, 'p', TODAY, NOW).tracked).toBe(60);
    expect(weekOf(r, 'w', TODAY, NOW).agentTracked).toBe(0);
  });

  it("counts agents' time apart, inside the total", () => {
    const r = setup();
    r.edit('task', 'a', { space_id: 'w' });
    time(r, 'e1', 'a', dayStartMs('2026-12-08'), 60);
    time(r, 'e2', 'a', dayStartMs('2026-12-09'), 25);
    r.timeentries.set('e2', { ...r.timeentries.get('e2')!, agent: 'Claude' });
    const w = weekOf(r, 'w', TODAY, NOW);
    expect([w.tracked, w.agentTracked]).toEqual([85, 25]);
  });
});
