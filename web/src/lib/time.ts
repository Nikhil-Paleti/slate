// Time spent on tasks. Each stretch of time is its own row (a timeentry)
// with a start and an end, added by hand after the fact: there are no timers.

import type { Replica } from './replica.svelte';
import type { Task, TimeEntry } from './types';

/** A task's time: its own entries, and with its subtasks' added. */
export interface TaskTime {
  own: number;
  total: number;
}

/** How far ahead of now an entry may end: clocks drift. Matches the server. */
const SLACK_MS = 5 * 60_000;

/** Entries that count: not deleted, on a task, with a start and an end. */
export function isLive(e: TimeEntry): boolean {
  return !e.deleted && e.started_at !== null && e.ended_at !== null && e.task_id !== null;
}

/** An entry's length in ms. */
export function durationOf(e: TimeEntry): number {
  if (e.started_at === null || e.ended_at === null) return 0;
  return Math.max(0, e.ended_at - e.started_at);
}

function newestFirst(a: TimeEntry, b: TimeEntry): number {
  return (b.started_at ?? 0) - (a.started_at ?? 0) || (a.id < b.id ? 1 : -1);
}

/** A task's live entries, newest first. */
export function entriesOf(entries: Iterable<TimeEntry>, taskId: string): TimeEntry[] {
  return [...entries].filter((e) => isLive(e) && e.task_id === taskId).sort(newestFirst);
}

/** Own and with-subtask time, for every task that has any. */
export function taskTimes(entries: Iterable<TimeEntry>, tasks: Iterable<Task>): Map<string, TaskTime> {
  const own = new Map<string, number>();
  for (const e of entries) {
    if (!isLive(e)) continue;
    own.set(e.task_id!, (own.get(e.task_id!) ?? 0) + durationOf(e));
  }
  const out = new Map<string, TaskTime>();
  for (const [id, ms] of own) out.set(id, { own: ms, total: ms });
  for (const i of tasks) {
    const ms = own.get(i.id);
    if (i.deleted || !i.parent_id || !ms) continue;
    const parent = out.get(i.parent_id) ?? { own: 0, total: 0 };
    parent.total += ms;
    out.set(i.parent_id, parent);
  }
  return out;
}

/** Time on each topic's live tasks (subtasks carry the topic too). */
export function topicTimes(entries: Iterable<TimeEntry>, tasks: ReadonlyMap<string, Task>): Map<string, number> {
  const out = new Map<string, number>();
  for (const e of entries) {
    if (!isLive(e)) continue;
    const i = tasks.get(e.task_id!);
    if (!i || i.deleted || !i.topic_id) continue;
    out.set(i.topic_id, (out.get(i.topic_id) ?? 0) + durationOf(e));
  }
  return out;
}

/** Why a start and end can't be saved, or null when they can. */
export function spanProblem(start: number, end: number | null, now: number): string | null {
  if (!Number.isFinite(start)) return 'Pick a start time.';
  if (end === null || !Number.isFinite(end)) return 'Pick an end time.';
  if (end < start) return 'It has to end after it starts.';
  if (end > now + SLACK_MS) return "It can't end in the future.";
  return null;
}

/** Adds time after the fact. Returns its id, or null when the span is wrong. */
export function addEntry(
  r: Replica,
  taskId: string,
  start: number,
  end: number,
  now: number,
  note = '',
): string | null {
  if (spanProblem(start, end, now)) return null;
  // The end goes before the start: the server refuses an entry with no end.
  return r.create('timeentry', {
    task_id: taskId,
    note: note.trim(),
    deleted: false,
    ended_at: end,
    started_at: start,
  });
}

/** Fixes an entry's times or note. Returns false when the span is wrong. */
export function editEntry(
  r: Replica,
  e: TimeEntry,
  change: { started_at?: number; ended_at?: number; note?: string },
  now: number,
): boolean {
  const start = change.started_at ?? e.started_at;
  const end = change.ended_at ?? e.ended_at;
  if (start === null || end === null || spanProblem(start, end, now)) return false;
  const fields: Partial<TimeEntry> = {};
  if (change.ended_at !== undefined && change.ended_at !== e.ended_at) fields.ended_at = change.ended_at;
  if (change.started_at !== undefined && change.started_at !== e.started_at) fields.started_at = change.started_at;
  const note = change.note?.trim();
  if (note !== undefined && note !== e.note) fields.note = note;
  r.edit('timeentry', e.id, fields);
  return true;
}

export function removeEntry(r: Replica, e: TimeEntry): void {
  r.edit('timeentry', e.id, { deleted: true });
}

export function restoreEntry(r: Replica, e: TimeEntry): void {
  r.edit('timeentry', e.id, { deleted: false });
}

/** 2h 05m, 25m or 0m, as the CLI writes it. */
export function formatLength(ms: number): string {
  const m = Math.floor(Math.max(0, ms) / 60_000);
  return m >= 60 ? `${Math.floor(m / 60)}h ${String(m % 60).padStart(2, '0')}m` : `${m}m`;
}

function pad(n: number): string {
  return String(n).padStart(2, '0');
}

/** A moment as this device's date and clock: ['2026-12-06', '09:05']. */
export function localParts(ms: number): [string, string] {
  const d = new Date(ms);
  return [`${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`, `${pad(d.getHours())}:${pad(d.getMinutes())}`];
}

/** A date and clock on this device back to Unix ms; NaN if either is off. */
export function fromLocalParts(day: string, clock: string): number {
  const d = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  const c = /^(\d{1,2}):(\d{2})$/.exec(clock);
  if (!d || !c) return Number.NaN;
  return new Date(Number(d[1]), Number(d[2]) - 1, Number(d[3]), Number(c[1]), Number(c[2])).getTime();
}

/**
 * Start and end from a form: one day, two clocks. An end before the start
 * means it ran past midnight. A blank end is null.
 */
export function spanFromForm(day: string, start: string, end: string): [number, number | null] {
  const s = fromLocalParts(day, start);
  if (!end.trim()) return [s, null];
  let e = fromLocalParts(day, end);
  if (e < s) {
    const [next] = localParts(fromLocalParts(day, '12:00') + 24 * 3_600_000);
    e = fromLocalParts(next, end);
  }
  return [s, e];
}
