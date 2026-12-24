import { describe, expect, it } from 'vitest';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import {
  addEntry,
  durationOf,
  editEntry,
  entriesOf,
  formatLength,
  taskTimes,
  localParts,
  topicTimes,
  removeEntry,
  spanFromForm,
  spanProblem,
} from './time';

const MIN = 60_000;
const T = Date.UTC(2026, 11, 6, 17, 0);
const fresh = () => new Replica(new MemoryStore(), 'web-test0001');

describe('time tracking', () => {
  it('adds, fixes and removes time after the fact', () => {
    const r = fresh();
    const now = T + 10 * 60 * MIN;
    expect(addEntry(r, 'i1', T + MIN, T, now)).toBeNull();
    expect(addEntry(r, 'i1', T, now + 60 * MIN, now)).toBeNull();
    const id = addEntry(r, 'i1', T, T + 90 * MIN, now, 'forms')!;
    const fields = r.outbox.filter((c) => c.id === id).map((c) => c.field);
    expect(fields.indexOf('ended_at')).toBeLessThan(fields.indexOf('started_at'));
    expect(durationOf(r.timeentries.get(id)!)).toBe(90 * MIN);

    const e = r.timeentries.get(id)!;
    expect(editEntry(r, e, { ended_at: T - MIN }, now)).toBe(false);
    expect(editEntry(r, e, { started_at: T + 30 * MIN, note: ' call ' }, now)).toBe(true);
    expect(r.timeentries.get(id)).toMatchObject({ started_at: T + 30 * MIN, ended_at: T + 90 * MIN, note: 'call' });

    const older = addEntry(r, 'i1', T - 60 * MIN, T - 30 * MIN, now)!;
    expect(entriesOf(r.timeentries.values(), 'i1').map((x) => x.id)).toEqual([id, older]);
    removeEntry(r, r.timeentries.get(older)!);
    expect(entriesOf(r.timeentries.values(), 'i1').map((x) => x.id)).toEqual([id]);
  });

  it('adds up each task and topic', () => {
    const r = fresh();
    r.edit('task', 'one', { topic_id: 'p1' });
    r.edit('task', 'two', { topic_id: 'p1' });
    addEntry(r, 'one', T, T + 10 * MIN, T + 99 * MIN);
    addEntry(r, 'one', T + 20 * MIN, T + 25 * MIN, T + 99 * MIN);
    addEntry(r, 'two', T, T + 20 * MIN, T + 99 * MIN);
    // An entry whose end hasn't arrived yet doesn't count.
    r.edit('timeentry', 'half', { task_id: 'other', started_at: T });

    const times = taskTimes(r.timeentries.values());
    expect([...times]).toEqual([['one', 15 * MIN], ['two', 20 * MIN]]);
    expect(topicTimes(r.timeentries.values(), r.tasks).get('p1')).toBe(35 * MIN);
  });

  it('writes lengths the way the CLI does', () => {
    expect(formatLength(0)).toBe('0m');
    expect(formatLength(25 * MIN + 59_000)).toBe('25m');
    expect(formatLength(125 * MIN)).toBe('2h 05m');
    expect(spanProblem(T, null, T)).toBe('Pick an end time.');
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
