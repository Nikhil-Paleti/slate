// Habit streaks, worked out on the device from its check-ins so a tick
// shows at once. The rules are the server's (src/habits.rs), and the tests
// are its tests: change one and change the other.
//
// Each day gets a mark: done, missed or passed over. Days the schedule
// doesn't ask for, skipped days and today before it's done are passed
// over, so they neither add to a streak nor break it. Per-week habits are
// marked a Monday-to-Sunday week at a time. A day runs until 4 AM.

import type { DayLevel } from 'mica';
import './glyphs';
import type { Replica } from './replica.svelte';
import type { Checkin, Habit, Schedule } from './types';
import { isoDate } from './view';

/** A tick at 1 AM still counts for the evening before. */
export const DAY_ENDS_HOUR = 4;

/**
 * The habit day it is now on this device: before 4 AM on the clock, the
 * day before. Read off the clock, not 4 hours back, so the day still turns
 * at 4 AM on the nights the clocks change.
 */
export function habitDay(now = new Date()): string {
  const d = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  if (now.getHours() < DAY_ENDS_HOUR) d.setDate(d.getDate() - 1);
  return isoDate(d);
}

/** `date` moved by `n` days. Both YYYY-MM-DD. */
export function addDays(date: string, n: number): string {
  const d = new Date(Date.UTC(+date.slice(0, 4), +date.slice(5, 7) - 1, +date.slice(8, 10) + n));
  return d.toISOString().slice(0, 10);
}

/** Monday = 1 ... Sunday = 7. */
export function weekday(date: string): number {
  const d = new Date(Date.UTC(+date.slice(0, 4), +date.slice(5, 7) - 1, +date.slice(8, 10)));
  return ((d.getUTCDay() + 6) % 7) + 1;
}

/** The Monday that starts `date`'s week. */
export function weekStart(date: string): string {
  return addDays(date, 1 - weekday(date));
}

/** A check-in's id: concurrent ticks of one day meet in one row. */
export function checkinId(habitId: string, date: string): string {
  return `${habitId}_${date.replaceAll('-', '')}`;
}

/** Whether the schedule asks for this day; any day suits a per-week habit. */
export function scheduledOn(s: Schedule, date: string): boolean {
  return 'days' in s ? s.days.includes(weekday(date)) : true;
}

export interface Day {
  count: number;
  skipped: boolean;
}

export interface Stats {
  /** What the streaks count. */
  unit: 'day' | 'week';
  current: number;
  best: number;
  /** Share of the last 30 days (or 4 weeks) done, passed days left out. */
  rate: number | null;
  /** Days done this week, Monday on. */
  weekDone: number;
  today: { date: string; count: number; skipped: boolean; done: boolean; due: boolean };
}

type Mark = 'done' | 'missed' | 'passed';

/** A habit's live check-ins by day, up to `today`. */
export function daysOf(checkins: Iterable<Checkin>, habitId: string, today: string): Map<string, Day> {
  const out = new Map<string, Day>();
  for (const c of checkins) {
    if (c.deleted || c.habit_id !== habitId || !c.date || c.date > today) continue;
    out.set(c.date, { count: c.count, skipped: c.skipped });
  }
  return out;
}

export function stats(
  schedule: Schedule,
  target: number,
  starts: string | null,
  days: ReadonlyMap<string, Day>,
  today: string,
): Stats {
  const day = (d: string): Day => days.get(d) ?? { count: 0, skipped: false };
  const done = (d: string) => day(d).count >= target;
  let weekDone = 0;
  for (let d = weekStart(today); d <= today; d = addDays(d, 1)) if (done(d)) weekDone++;

  let first = starts;
  if (first === null) for (const d of days.keys()) if (first === null || d < first) first = d;
  const perWeek = 'per_week' in schedule ? schedule.per_week : null;
  const marks: [string, Mark][] =
    first === null || first > today
      ? []
      : perWeek !== null
        ? weekMarks(perWeek, first, today, done, day)
        : dayMarks(schedule, first, today, done, day);

  let run = 0;
  let best = 0;
  for (const [, m] of marks) {
    if (m === 'done') best = Math.max(best, ++run);
    else if (m === 'missed') run = 0;
  }

  const window = perWeek !== null ? weekStart(addDays(today, -28)) : addDays(today, -29);
  let hit = 0;
  let counted = 0;
  for (const [d, m] of marks) {
    if (d < window || m === 'passed') continue;
    counted++;
    if (m === 'done') hit++;
  }

  const t = day(today);
  return {
    unit: perWeek !== null ? 'week' : 'day',
    current: run,
    best,
    rate: counted ? hit / counted : null,
    weekDone,
    today: {
      date: today,
      count: t.count,
      skipped: t.skipped,
      done: done(today),
      due: perWeek !== null ? weekDone < perWeek || done(today) : scheduledOn(schedule, today),
    },
  };
}

function dayMarks(
  s: Schedule,
  first: string,
  today: string,
  done: (d: string) => boolean,
  day: (d: string) => Day,
): [string, Mark][] {
  const out: [string, Mark][] = [];
  for (let d = first; d <= today; d = addDays(d, 1)) {
    const mark: Mark = !scheduledOn(s, d)
      ? 'passed'
      : done(d)
        ? 'done'
        : day(d).skipped || d === today
          ? 'passed'
          : 'missed';
    out.push([d, mark]);
  }
  return out;
}

/**
 * A week is done with `n` done days. The week under way, the first week
 * (it may start part way through) and a week whose skips made up the
 * shortfall are passed over.
 */
function weekMarks(
  n: number,
  first: string,
  today: string,
  done: (d: string) => boolean,
  day: (d: string) => Day,
): [string, Mark][] {
  const out: [string, Mark][] = [];
  const thisWeek = weekStart(today);
  for (let monday = weekStart(first); monday <= thisWeek; monday = addDays(monday, 7)) {
    let hits = 0;
    let skips = 0;
    for (let i = 0; i < 7; i++) {
      const d = addDays(monday, i);
      if (d < first || d > today) continue;
      if (done(d)) hits++;
      else if (day(d).skipped) skips++;
    }
    const mark: Mark =
      hits >= n ? 'done' : monday === thisWeek || monday < first || hits + skips >= n ? 'passed' : 'missed';
    out.push([monday, mark]);
  }
  return out;
}

/** A habit's stats from what the device holds. */
export function habitStats(r: Replica, h: Habit, today: string): Stats {
  return stats(h.schedule, h.target, h.starts, daysOf(r.checkins.values(), h.id, today), today);
}

/** How a habit stood on one day: its count, skip, and whether it was due and done. */
export function habitOn(r: Replica, h: Habit, date: string): Stats['today'] {
  return habitStats(r, h, date).today;
}

/** The day strip's ring for a day: one segment per habit due or done that day, in its hue. */
export function stripMarks(r: Replica, habits: Habit[], date: string): { color: string; done: boolean }[] {
  return habits
    .filter((h) => !h.starts || date >= h.starts)
    .map((h) => ({ h, t: habitOn(r, h, date) }))
    .filter(({ t }) => t.due || t.done)
    .map(({ h, t }) => ({ color: habitHue(h), done: t.done }));
}

/**
 * Sets a day's check-in, as the server's PUT does: a skip clears the
 * count, a count clears the skip.
 */
export function checkIn(r: Replica, h: Habit, date: string, tick: { count?: number; skipped?: boolean }): void {
  const id = checkinId(h.id, date);
  const old = r.checkins.get(id);
  const fields: Partial<Checkin> = {};
  if (!old || old.deleted) Object.assign(fields, { habit_id: h.id, date, deleted: false });
  let { count, skipped } = tick;
  if (skipped) count = 0;
  if (count !== undefined && count > 0) skipped = false;
  if (count !== undefined && count !== old?.count) fields.count = Math.min(Math.max(count, 0), 999);
  if (skipped !== undefined && skipped !== old?.skipped) fields.skipped = skipped;
  if (Object.keys(fields).length) r.edit('checkin', id, fields);
}

/** One tap: a plain habit flips done and undone; a counted one goes up by one, then back to none. */
export function tap(r: Replica, h: Habit, date: string): void {
  const now = r.checkins.get(checkinId(h.id, date));
  const count = now && !now.deleted ? now.count : 0;
  checkIn(r, h, date, { count: count >= h.target ? 0 : count + 1 });
}

/** A day's live check-in, if it has one. */
function checkinOn(r: Replica, h: Habit, date: string): Checkin | null {
  const c = r.checkins.get(checkinId(h.id, date));
  return c && !c.deleted ? c : null;
}

/**
 * How a day went, as mica's day grids draw it: the share of the target
 * done, "rest" for a day off, null for a day the schedule doesn't ask for.
 */
export function dayMark(r: Replica, h: Habit, date: string): DayLevel {
  const c = checkinOn(r, h, date);
  if (c?.skipped) return 'rest';
  if (c && c.count > 0) return Math.min(1, c.count / h.target);
  if (!scheduledOn(h.schedule, date)) return null;
  return 0;
}

/** A day's name for screen readers and tooltips: "Mon, Dec 7, 2026: 2 of 3". */
export function dayName(r: Replica, h: Habit, date: string, level: DayLevel): string {
  const when = new Date(`${date}T12:00`).toLocaleDateString(undefined, {
    weekday: 'short',
    month: 'short',
    day: 'numeric',
    year: 'numeric',
  });
  const how =
    level === null
      ? 'not due'
      : level === 'rest'
        ? 'skipped'
        : level >= 1
          ? 'done'
          : level > 0
            ? `${checkinOn(r, h, date)?.count ?? 0} of ${h.target}`
            : 'not done';
  return `${when}: ${how}`;
}

/**
 * The share of each weekday done over the last `weeks` weeks, Sunday
 * first: of the Mondays the schedule asked for, how many were done.
 * Skipped days, days before the habit began and today until it's done are
 * left out; a weekday with none left is null.
 */
export function weekdayRates(r: Replica, h: Habit, today: string, weeks = 12): (number | null)[] {
  let first = h.starts;
  if (first === null)
    for (const c of r.checkins.values())
      if (!c.deleted && c.habit_id === h.id && c.date && (first === null || c.date < first)) first = c.date;
  const done = [0, 0, 0, 0, 0, 0, 0];
  const counted = [0, 0, 0, 0, 0, 0, 0];
  if (first !== null)
    for (let d = addDays(today, 1 - 7 * weeks); d <= today; d = addDays(d, 1)) {
      if (d < first || !scheduledOn(h.schedule, d)) continue;
      const c = checkinOn(r, h, d);
      const hit = !!c && c.count >= h.target;
      if (c?.skipped || (d === today && !hit)) continue;
      const i = weekday(d) % 7;
      counted[i]!++;
      if (hit) done[i]!++;
    }
  return counted.map((n, i) => (n ? done[i]! / n : null));
}

/** "Every day", "Mon Wed Fri", "3× a week", with ", 8× a day" for targets. */
export function scheduleText(h: Pick<Habit, 'schedule' | 'target'>): string {
  const s = h.schedule;
  const names = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
  let text =
    'per_week' in s
      ? `${s.per_week}× a week`
      : 'days' in s
        ? s.days.map((d) => names[d - 1]).join(' ')
        : 'Every day';
  if (h.target > 1) text += `, ${h.target}× a day`;
  return text;
}

/** Live, unarchived habits first by position. */
export function activeHabits(habits: Iterable<Habit>, spaceId: string | null = null): Habit[] {
  return [...habits]
    .filter((h) => !h.deleted && !h.archived && (spaceId === null || h.space_id === spaceId))
    .sort((a, b) => (a.position < b.position ? -1 : a.position > b.position ? 1 : a.created - b.created));
}

/** The hues a habit can take, in the order new habits get them. */
export const HABIT_HUES = ['blue', 'orange', 'teal', 'amber', 'purple', 'pink', 'green', 'red'] as const;

/** Every color the server takes; gray is allowed but never picked for you. */
export const HABIT_COLORS: readonly string[] = [...HABIT_HUES, 'gray'];

/**
 * A habit's hue: its own color, or for one left to the app, a hue worked out
 * from its id, so it never shifts when habits are added or moved.
 */
export function habitHue(h: Pick<Habit, 'id' | 'color'>): string {
  if (HABIT_COLORS.includes(h.color)) return h.color;
  let n = 0;
  for (const c of h.id) n = (n * 31 + c.charCodeAt(0)) >>> 0;
  return HABIT_HUES[n % HABIT_HUES.length]!;
}

/** Hues as the habit screens offer them, with gray last. */
export const COLOR_OPTIONS: { value: string; label: string }[] = HABIT_COLORS.map((c) => ({
  value: c,
  label: c[0]!.toUpperCase() + c.slice(1),
}));

/** Icons the habit screens offer, from mica's set. */
export const HABIT_ICONS = ['book', 'dumbbell', 'drop', 'pen', 'music', 'moon', 'sun', 'flame', 'star', 'target', 'clock', 'note'] as const;

/** The hue for a new habit: the one fewest live habits use, first in order on a tie. */
export function nextHue(habits: Iterable<Habit>): string {
  const used = new Map<string, number>(HABIT_HUES.map((h) => [h, 0]));
  for (const h of habits) {
    if (h.deleted || h.archived) continue;
    const hue = habitHue(h);
    if (used.has(hue)) used.set(hue, used.get(hue)! + 1);
  }
  let best: string = HABIT_HUES[0];
  for (const hue of HABIT_HUES) if (used.get(hue)! < used.get(best)!) best = hue;
  return best;
}

/** The choices for how often a habit is due, as the habit screens offer them. */
export const OFTEN_OPTIONS: { value: string; label: string }[] = [
  { value: 'day', label: 'Every day' },
  { value: 'days', label: 'On set days' },
  ...[1, 2, 3, 4, 5, 6].map((n) => ({ value: String(n), label: `${n}× a week` })),
];
