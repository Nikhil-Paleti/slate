import { describe, expect, it } from 'vitest';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { hlc } from './test/fake-server';
import {
  addEntry,
  durationOf,
  editEntry,
  entriesOf,
  formatClock,
  formatLength,
  taskTimes,
  localParts,
  projectTimes,
  removeEntry,
  runningEntries,
  spanFromForm,
  spanProblem,
  startTimer,
  stopTask,
  stopTimer,
  toggleTimer,
} from './time';
import type { LoggedChange } from './types';

const MIN = 60_000;
const T = Date.UTC(2026, 11, 6, 17, 0);
const fresh = () => new Replica(new MemoryStore(), 'web-test0001');

describe('time tracking', () => {
  const timed = (r: Replica) => runningEntries(r.timeentries.values()).map((e) => e.task_id);

  it('toggles a task timer beside the others, and Shift switches to it', () => {
    const r = fresh();
    expect(toggleTimer(r, 'i1', T)).toBe(true);
    expect(toggleTimer(r, 'i2', T + MIN)).toBe(true);
    expect(timed(r)).toEqual(['i2', 'i1']);
    expect(toggleTimer(r, 'i2', T + 2 * MIN)).toBe(false);
    expect(timed(r)).toEqual(['i1']);
    // Shift+T: only this one runs.
    expect(toggleTimer(r, 'i2', T + 3 * MIN, true)).toBe(true);
    expect(timed(r)).toEqual(['i2']);
    expect(entriesOf(r.timeentries.values(), 'i1')[0]!.ended_at).toBe(T + 3 * MIN);
    // Shift+T on the only one running keeps it.
    expect(toggleTimer(r, 'i2', T + 4 * MIN, true)).toBe(true);
    expect(timed(r)).toEqual(['i2']);
  });

  it('runs a timer per task', () => {
    const r = fresh();
    const a = startTimer(r, 'i1', T, ' receipts ');
    expect(runningEntries(r.timeentries.values())[0]?.id).toBe(a);
    expect(r.timeentries.get(a)).toMatchObject({ task_id: 'i1', note: 'receipts', ended_at: null });
    // The start is the last field sent, so the entry isn't running before it lands.
    expect(r.outbox.filter((c) => c.id === a).at(-1)?.field).toBe('started_at');

    expect(startTimer(r, 'i1', T + MIN)).toBe(a);
    const b = startTimer(r, 'i2', T + 30 * MIN);
    expect(r.timeentries.get(a)?.ended_at).toBeNull();
    expect(runningEntries(r.timeentries.values())[0]?.id).toBe(b);

    expect(stopTask(r, 'i1', T + 40 * MIN).map((e) => e.id)).toEqual([a]);
    expect(stopTask(r, 'i1', T + 41 * MIN)).toEqual([]);
    startTimer(r, 'i1', T + 42 * MIN);
    expect(stopTimer(r, T + 45 * MIN).map((e) => e.task_id).sort()).toEqual(['i1', 'i2']);
    expect(runningEntries(r.timeentries.values())).toEqual([]);
    expect(stopTimer(r, T + 50 * MIN)).toEqual([]);
    expect(durationOf(r.timeentries.get(b)!, T + 99 * MIN)).toBe(15 * MIN);
  });

  it('shows both until the server settles two starts on one task', () => {
    const r = fresh();
    const pulled = (id: string, field: string, value: unknown, ms: number) =>
      ({ entity: 'timeentry', id, field, value, hlc: hlc(ms), seq: ms, author: 'Nikhil' }) as LoggedChange;
    const mine = startTimer(r, 'i1', T);
    r.applyRemote(pulled('phone', 'task_id', 'i1', 1), true);
    r.applyRemote(pulled('phone', 'started_at', T + 5 * MIN, 2), true);
    expect(r.timeentries.get(mine)?.ended_at).toBeNull();
    // Until the server deletes the later one, both show.
    expect(runningEntries(r.timeentries.values())[0]?.id).toBe('phone');
    expect(timed(r)).toEqual(['i1', 'i1']);
    expect(r.agentEdits.size).toBe(0);
  });

  it('adds, fixes and removes time after the fact', () => {
    const r = fresh();
    const now = T + 10 * 60 * MIN;
    expect(addEntry(r, 'i1', T + MIN, T, now)).toBeNull();
    expect(addEntry(r, 'i1', T, now + 60 * MIN, now)).toBeNull();
    const id = addEntry(r, 'i1', T, T + 90 * MIN, now, 'forms')!;
    const fields = r.outbox.filter((c) => c.id === id).map((c) => c.field);
    expect(fields.indexOf('ended_at')).toBeLessThan(fields.indexOf('started_at'));
    expect(runningEntries(r.timeentries.values())).toEqual([]);

    const e = r.timeentries.get(id)!;
    expect(editEntry(r, e, { ended_at: T - MIN }, now)).toBe(false);
    expect(editEntry(r, e, { started_at: T + 30 * MIN, note: ' call ' }, now)).toBe(true);
    expect(r.timeentries.get(id)).toMatchObject({ started_at: T + 30 * MIN, ended_at: T + 90 * MIN, note: 'call' });

    const older = addEntry(r, 'i1', T - 60 * MIN, T - 30 * MIN, now)!;
    expect(entriesOf(r.timeentries.values(), 'i1').map((x) => x.id)).toEqual([id, older]);
    removeEntry(r, r.timeentries.get(older)!);
    expect(entriesOf(r.timeentries.values(), 'i1').map((x) => x.id)).toEqual([id]);
  });

  it('adds subtasks into parents and tasks into projects', () => {
    const r = fresh();
    const task = (id: string, parent_id: string | null, project_id: string | null, deleted = false) =>
      r.edit('task', id, { parent_id, project_id, deleted });
    task('parent', null, 'p1');
    task('child', 'parent', 'p1');
    task('gone', 'parent', 'p1', true);
    task('other', null, null);
    addEntry(r, 'parent', T, T + 10 * MIN, T + 99 * MIN);
    addEntry(r, 'child', T, T + 20 * MIN, T + 99 * MIN);
    addEntry(r, 'gone', T, T + 40 * MIN, T + 99 * MIN);
    startTimer(r, 'other', T + 90 * MIN);

    const now = T + 95 * MIN;
    const times = taskTimes(r.timeentries.values(), r.tasks.values(), now);
    expect(times.get('parent')).toEqual({ own: 10 * MIN, total: 30 * MIN });
    expect(times.get('child')).toEqual({ own: 20 * MIN, total: 20 * MIN });
    expect(times.get('other')).toEqual({ own: 5 * MIN, total: 5 * MIN });
    expect(projectTimes(r.timeentries.values(), r.tasks, now).get('p1')).toBe(30 * MIN);
  });

  it('writes lengths the way the CLI does', () => {
    expect(formatLength(0)).toBe('0m');
    expect(formatLength(25 * MIN + 59_000)).toBe('25m');
    expect(formatLength(125 * MIN)).toBe('2h 05m');
    expect(formatClock(247_000)).toBe('4:07');
    expect(formatClock(3_847_000)).toBe('1:04:07');
    expect(spanProblem(T, null, T)).toBeNull();
    expect(spanProblem(Number.NaN, null, T)).toBe('Pick a start time.');
  });
});

describe('time forms', () => {
  it('reads a day and two clocks, running past midnight', () => {
    const at = (day: string, clock: string) => new Date(`${day}T${clock}:00`).getTime();
    expect(localParts(at('2026-12-06', '09:05'))).toEqual(['2026-12-06', '09:05']);
    expect(spanFromForm('2026-12-06', '9:00', '10:30')).toEqual([at('2026-12-06', '09:00'), at('2026-12-06', '10:30')]);
    expect(spanFromForm('2026-12-06', '23:00', '01:00')).toEqual([at('2026-12-06', '23:00'), at('2026-12-07', '01:00')]);
    expect(spanFromForm('2026-12-06', '09:00', '')).toEqual([at('2026-12-06', '09:00'), null]);
    expect(spanFromForm('2026-12-06', 'soon', '')[0]).toBeNaN();
  });
});
