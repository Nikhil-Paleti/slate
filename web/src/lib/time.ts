// Time spent on issues. Each stretch of time is its own row (a timeentry):
// it runs while it has a start and no end. One timer runs at a time; the
// server stops older ones when two devices start one, and this file stops
// the running one before starting another so the screen agrees at once.

import type { Replica } from './replica.svelte';
import type { Issue, TimeEntry } from './types';

/** An issue's time: its own entries, and with its sub-issues' added. */
export interface IssueTime {
  own: number;
  total: number;
}

/** How far ahead of now an entry may end: clocks drift. Matches the server. */
const SLACK_MS = 5 * 60_000;

/** Entries that count: not deleted and started. */
export function isLive(e: TimeEntry): boolean {
  return !e.deleted && e.started_at !== null && e.issue_id !== null;
}

/** An entry's length in ms, counting a running one up to now. */
export function durationOf(e: TimeEntry, now: number): number {
  if (e.started_at === null) return 0;
  return Math.max(0, (e.ended_at ?? now) - e.started_at);
}

function newestFirst(a: TimeEntry, b: TimeEntry): number {
  return (b.started_at ?? 0) - (a.started_at ?? 0) || (a.id < b.id ? 1 : -1);
}

/** An issue's live entries, newest first. */
export function entriesOf(entries: Iterable<TimeEntry>, issueId: string): TimeEntry[] {
  return [...entries].filter((e) => isLive(e) && e.issue_id === issueId).sort(newestFirst);
}

/** Every entry still running, newest first. Usually none or one. */
function runningEntries(entries: Iterable<TimeEntry>): TimeEntry[] {
  return [...entries].filter((e) => isLive(e) && e.ended_at === null).sort(newestFirst);
}

/** The running timer: the one started last, as the server picks it. */
export function runningEntry(entries: Iterable<TimeEntry>): TimeEntry | null {
  return runningEntries(entries)[0] ?? null;
}

/** Own and with-sub-issue time, for every issue that has any. */
export function issueTimes(
  entries: Iterable<TimeEntry>,
  issues: Iterable<Issue>,
  now: number,
): Map<string, IssueTime> {
  const own = new Map<string, number>();
  for (const e of entries) {
    if (!isLive(e)) continue;
    own.set(e.issue_id!, (own.get(e.issue_id!) ?? 0) + durationOf(e, now));
  }
  const out = new Map<string, IssueTime>();
  for (const [id, ms] of own) out.set(id, { own: ms, total: ms });
  for (const i of issues) {
    const ms = own.get(i.id);
    if (i.deleted || !i.parent_id || !ms) continue;
    const parent = out.get(i.parent_id) ?? { own: 0, total: 0 };
    parent.total += ms;
    out.set(i.parent_id, parent);
  }
  return out;
}

/** Time on each project's live issues (sub-issues carry the project too). */
export function projectTimes(
  entries: Iterable<TimeEntry>,
  issues: ReadonlyMap<string, Issue>,
  now: number,
): Map<string, number> {
  const out = new Map<string, number>();
  for (const e of entries) {
    if (!isLive(e)) continue;
    const i = issues.get(e.issue_id!);
    if (!i || i.deleted || !i.project_id) continue;
    out.set(i.project_id, (out.get(i.project_id) ?? 0) + durationOf(e, now));
  }
  return out;
}

/** Stops whatever runs, at `now`. Returns the entries it stopped. */
export function stopTimer(r: Replica, now: number): TimeEntry[] {
  const running = runningEntries(r.timeentries.values());
  for (const e of running) r.edit('timeentry', e.id, { ended_at: Math.max(now, e.started_at!) });
  return running;
}

/**
 * Starts timing an issue, stopping the timer that ran. Starting the issue
 * that already runs changes nothing. Returns the running entry's id.
 */
export function startTimer(r: Replica, issueId: string, now: number, note = ''): string {
  const current = runningEntry(r.timeentries.values());
  if (current?.issue_id === issueId) return current.id;
  stopTimer(r, now);
  // The start goes last: until it lands the entry isn't running.
  return r.create('timeentry', { issue_id: issueId, note: note.trim(), deleted: false, started_at: now });
}

/** Why a start and end can't be saved, or null when they can. */
export function spanProblem(start: number, end: number | null, now: number): string | null {
  if (!Number.isFinite(start)) return 'Pick a start time.';
  if (end === null) return null;
  if (!Number.isFinite(end)) return 'Pick an end time.';
  if (end < start) return 'It has to end after it starts.';
  if (end > now + SLACK_MS) return "It can't end in the future.";
  return null;
}

/** Adds time after the fact. Returns its id, or null when the span is wrong. */
export function addEntry(
  r: Replica,
  issueId: string,
  start: number,
  end: number,
  now: number,
  note = '',
): string | null {
  if (spanProblem(start, end, now)) return null;
  // The end goes before the start so it never runs, even for a moment.
  return r.create('timeentry', {
    issue_id: issueId,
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
  if (start === null || spanProblem(start, end, now)) return false;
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

/** A ticking clock: 4:07, or 1:04:07 past an hour. */
export function formatClock(ms: number): string {
  const s = Math.floor(Math.max(0, ms) / 1000);
  const h = Math.floor(s / 3600);
  const mm = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, '0');
  return h ? `${h}:${String(mm).padStart(2, '0')}:${ss}` : `${mm}:${ss}`;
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
 * means it ran past midnight. A blank end is null (still running).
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
