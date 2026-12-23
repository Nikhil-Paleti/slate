import { toasts } from 'mica';
import { describe, expect, it } from 'vitest';
import { Activity, IDLE_MS, IdleNudge, idleSince, newestChange } from './idle';
import { MemoryStore } from './persist';
import { Replica } from './replica.svelte';
import { runningEntries, startTimer, stopTask } from './time';
import type { TimeEntry } from './types';

const MIN = 60_000;
const T = Date.UTC(2026, 11, 10, 17, 0);

function entry(started_at: number | null, ended_at: number | null = null): TimeEntry {
  return { id: 'e', deleted: false, created: 0, updated: 0, task_id: 't', started_at, ended_at, note: '', agent: null };
}

describe('the idle nudge', () => {
  it('waits an hour after the start or the last thing that happened, whichever is later', () => {
    expect(idleSince(null, 0, T)).toBeNull();
    expect(idleSince(entry(T - 2 * IDLE_MS, T - MIN), 0, T)).toBeNull();
    expect(idleSince(entry(T - 59 * MIN), 0, T)).toBeNull();
    expect(idleSince(entry(T - 60 * MIN), 0, T)).toBe(T - 60 * MIN);
    expect(idleSince(entry(T - 3 * IDLE_MS), T - 30 * MIN, T)).toBeNull();
    expect(idleSince(entry(T - 3 * IDLE_MS), T - 90 * MIN, T)).toBe(T - 90 * MIN);
  });

  it('remembers the last press across reloads, saving at most twice a minute', () => {
    const storage = new Map<string, string>();
    const store = { getItem: (k: string) => storage.get(k) ?? null, setItem: (k: string, v: string) => void storage.set(k, v) };
    const a = new Activity(store);
    expect(a.last).toBe(0);
    a.touch(T);
    a.touch(T + 10_000);
    expect(a.last).toBe(T);
    a.touch(T + 40_000);
    expect(new Activity(store).last).toBe(T + 40_000);
  });

  it('counts a change from any device as something happening', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    expect(newestChange(r)).toBe(0);
    const before = Date.now();
    r.edit('task', 't1', { title: 'Taxes', status: 'todo' });
    expect(newestChange(r)).toBeGreaterThanOrEqual(before);
  });

  it('asks once per quiet stretch, stops at the last thing that happened, and goes when the timer does', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const storage = new Map<string, string>();
    const activity = new Activity({ getItem: (k) => storage.get(k) ?? null, setItem: (k, v) => void storage.set(k, v) });
    const idle = new IdleNudge(r, activity, () => 'WRK-12');
    const start = Date.now();
    startTimer(r, 't1', start);
    const shown = () => toasts.filter((t) => t.id === 'idle');

    idle.check(start + 30 * MIN);
    expect(shown()).toEqual([]);
    idle.check(start + 61 * MIN);
    expect(shown()).toHaveLength(1);
    expect(shown()[0]!.text).toMatch(/^Still on WRK-12\? Nothing has happened in slate since /);
    expect(shown()[0]!.duration).toBe(0);
    idle.check(start + 62 * MIN);
    expect(shown()).toHaveLength(1);

    shown()[0]!.action!.run();
    expect(runningEntries(r.timeentries.values())).toEqual([]);
    const ended = [...r.timeentries.values()][0]!;
    expect(ended.ended_at).toBeGreaterThanOrEqual(start);
    expect(ended.ended_at).toBeLessThan(start + MIN);

    // A new timer drops the old nudge.
    startTimer(r, 't2', start + 63 * MIN);
    idle.check(start + 63 * MIN);
    expect(shown()).toEqual([]);
  });

  it('covers every running timer in one nudge', () => {
    const r = new Replica(new MemoryStore(), 'web-test0001');
    const activity = new Activity({ getItem: () => null, setItem: () => {} });
    const idle = new IdleNudge(r, activity, (id) => ({ t1: 'WRK-1', t2: 'PER-2', t3: 'WRK-3' })[id]!);
    const start = Date.now();
    startTimer(r, 't1', start - MIN);
    startTimer(r, 't2', start);
    const shown = () => toasts.filter((t) => t.id === 'idle');

    idle.check(start + 61 * MIN);
    expect(shown()).toHaveLength(1);
    expect(shown()[0]!.text).toMatch(/^Still on WRK-1 and PER-2\? /);
    expect(shown()[0]!.action!.label).toMatch(/^Stop all at /);
    shown()[0]!.action!.run();
    expect(runningEntries(r.timeentries.values())).toEqual([]);

    // Stopping one changes the set, so the nudge goes.
    startTimer(r, 't1', start + 62 * MIN);
    startTimer(r, 't3', start + 63 * MIN);
    idle.check(start + 124 * MIN);
    expect(shown()[0]!.text).toMatch(/^Still on WRK-1 and WRK-3\? /);
    stopTask(r, 't3', start + 125 * MIN);
    activity.touch(start + 125 * MIN);
    idle.check(start + 125 * MIN);
    expect(shown()).toEqual([]);
  });
});
