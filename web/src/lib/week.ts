// A space's week against the hours he gave it, worked out on the device
// so it moves as soon as he plans or tracks something. The rules are the
// server's (src/capacity.rs), and the tests are its tests: change one and
// change the other.
//
// Every number comes from his settings and his history; nothing has a
// default. A space with no weekly hours still gets its planned and
// tracked time, just no left or over.
//
// Planned time for a week is:
// - tasks set for the week (Do on inside it) or in progress: each one's
//   estimate times his accuracy factor, less time already on it before
//   the week started;
// - habits with minutes: sessions the schedule asks for times the daily
//   target times the minutes;
// - active interests with a budget in the space: whatever of the budget
//   their own tasks and habits above don't already fill.
//
// The accuracy factor is the median of tracked time over estimate for the
// space's last 20 done tasks that have both, and 1 until there are 5.

import type { AreaRows } from './areas';
import { addDays, DAY_ENDS_HOUR, weekStart } from './habits';
import { interestIdOf } from './interests';
import { durationOf, isLive } from './time';
import { isNote, type Habit, type Interest, type Schedule, type Space, type Task, type TimeEntry } from './types';

/** Done tasks the factor looks back over. */
const FACTOR_TASKS = 20;
/** Done tasks needed before the factor moves off 1. */
const FACTOR_MIN = 5;
const MINUTE = 60_000;

/** One space's week, in minutes, as GET /api/spaces/{id}/week gives it. */
export interface Week {
  /** The Monday it starts, YYYY-MM-DD. */
  start: string;
  /** His hours for the space, or null until he sets them. */
  hours: number | null;
  planned: number;
  tasks: number;
  habits: number;
  interests: number;
  tracked: number;
  /** The part of `tracked` on entries agents started or logged. */
  agentTracked: number;
  /** Hours not yet planned; null with no hours set. */
  left: number | null;
  /** Planned past his hours; null with no hours set. */
  over: number | null;
  /** How long tasks take against their estimates. */
  factor: number;
  /** How many done tasks the factor comes from. */
  factorFrom: number;
  /** Planned tasks with no estimate, so not counted. */
  unestimated: number;
  /** Habits with no minutes, so not counted. */
  habitsWithoutMinutes: number;
}

/** The rows a week is worked out from, as the replica keeps them. */
interface Tables extends AreaRows {
  readonly spaces: ReadonlyMap<string, Space>;
  readonly tasks: ReadonlyMap<string, Task>;
  readonly habits: ReadonlyMap<string, Habit>;
  readonly timeentries: ReadonlyMap<string, TimeEntry>;
}

/** Unix ms when `date`'s day starts on this device: 4 AM, as habit days do. */
export function dayStartMs(date: string): number {
  return new Date(+date.slice(0, 4), +date.slice(5, 7) - 1, +date.slice(8, 10), DAY_ENDS_HOUR).getTime();
}

/** Sessions a schedule asks for in a whole week. */
export function sessions(s: Schedule): number {
  if ('days' in s) return s.days.length;
  if ('per_week' in s) return s.per_week;
  return 7;
}

/** Live entries by task id. */
function entriesByTask(entries: Iterable<TimeEntry>): Map<string, TimeEntry[]> {
  const out = new Map<string, TimeEntry[]>();
  for (const e of entries) {
    if (!isLive(e)) continue;
    const list = out.get(e.task_id!);
    if (list) list.push(e);
    else out.set(e.task_id!, [e]);
  }
  return out;
}

/** The median of tracked over estimated for the space's recent done tasks, and how many it came from. */
export function factor(r: Tables, spaceId: string, now: number, byTask = entriesByTask(r.timeentries.values())): [number, number] {
  const ratios = [...r.tasks.values()]
    .filter((t) => t.space_id === spaceId && !t.deleted && !isNote(t) && t.status === 'done' && t.estimate !== null)
    .map((t) => ({ t, ms: (byTask.get(t.id) ?? []).reduce((a, e) => a + durationOf(e, now), 0) }))
    .filter(({ ms }) => ms > 0)
    .sort((a, b) => (b.t.completed ?? 0) - (a.t.completed ?? 0))
    .slice(0, FACTOR_TASKS)
    .map(({ t, ms }) => ms / MINUTE / t.estimate!);
  const n = ratios.length;
  if (n < FACTOR_MIN) return [1, n];
  ratios.sort((a, b) => a - b);
  const mid = Math.floor(n / 2);
  const median = n % 2 === 0 ? (ratios[mid - 1]! + ratios[mid]!) / 2 : ratios[mid]!;
  return [Math.round(median * 100) / 100, n];
}

/** The week `today` falls in, for one space. `now` counts running timers up to it. */
export function weekOf(r: Tables, spaceId: string, today: string, now: number): Week {
  const start = weekStart(today);
  const end = addDays(start, 6);
  const from = dayStartMs(start);
  const to = dayStartMs(addDays(end, 1));
  const hours = r.spaces.get(spaceId)?.weekly_min ?? null;
  const byTask = entriesByTask(r.timeentries.values());
  const [f, factorFrom] = factor(r, spaceId, now, byTask);

  // Per interest: what its own tasks and habits already plan.
  const byInterest = new Map<string, number>();
  const toInterest = (id: string | null | undefined, m: number) => {
    if (id) byInterest.set(id, (byInterest.get(id) ?? 0) + m);
  };

  let tasks = 0;
  let unestimated = 0;
  const planned = (t: Task) =>
    t.status === 'in_progress' ||
    ((t.status === 'backlog' || t.status === 'todo') && t.do_on !== null && t.do_on >= start && t.do_on <= end);
  for (const t of r.tasks.values()) {
    if (t.space_id !== spaceId || t.deleted || isNote(t) || !planned(t)) continue;
    if (t.estimate === null) {
      unestimated++;
      continue;
    }
    const before = (byTask.get(t.id) ?? [])
      .filter((e) => e.started_at! < from)
      .reduce((a, e) => a + durationOf(e, now), 0);
    const left = Math.max(0, Math.round(t.estimate * f) - Math.floor(before / MINUTE));
    tasks += left;
    toInterest(interestIdOf(t, r), left);
  }

  let habits = 0;
  let habitsWithoutMinutes = 0;
  for (const h of r.habits.values()) {
    if (h.space_id !== spaceId || h.deleted || h.archived || (h.starts !== null && h.starts > end)) continue;
    if (h.minutes === null) {
      habitsWithoutMinutes++;
      continue;
    }
    const m = sessions(h.schedule) * h.target * h.minutes;
    habits += m;
    toInterest(h.interest_id, m);
  }

  let interests = 0;
  for (const i of r.interests.values()) {
    const budget = i.budget?.[spaceId];
    if (i.deleted || i.state !== 'active' || budget === undefined) continue;
    interests += Math.max(0, budget - (byInterest.get(i.id) ?? 0));
  }

  let trackedMs = 0;
  let agentMs = 0;
  for (const e of r.timeentries.values()) {
    if (!isLive(e) || r.tasks.get(e.task_id!)?.space_id !== spaceId) continue;
    const ms = Math.max(0, Math.min(e.ended_at ?? now, to) - Math.max(e.started_at!, from));
    trackedMs += ms;
    if (e.agent) agentMs += ms;
  }

  const total = tasks + habits + interests;
  return {
    start,
    hours,
    planned: total,
    tasks,
    habits,
    interests,
    tracked: Math.floor(trackedMs / MINUTE),
    agentTracked: Math.floor(agentMs / MINUTE),
    left: hours === null ? null : Math.max(0, hours - total),
    over: hours === null ? null : Math.max(0, total - hours),
    factor: f,
    factorFrom,
    unestimated,
    habitsWithoutMinutes,
  };
}

/** A space his hours would be past, and by how much, in minutes. */
export interface Overrun {
  spaceId: string;
  over: number;
  hours: number;
}

/**
 * The spaces whose week would be past his hours with `i` active, for each
 * space it has a budget in. Only a warning: nothing stops him.
 */
export function overIfActive(r: Tables, i: Interest, today: string, now: number): Overrun[] {
  const interests = new Map(r.interests);
  interests.set(i.id, { ...i, state: 'active' });
  const { spaces, projects, tasks, habits, timeentries, moreAreas } = r;
  const tables: Tables = { spaces, projects, tasks, habits, timeentries, moreAreas, interests };
  return Object.keys(i.budget ?? {}).flatMap((spaceId) => {
    const w = weekOf(tables, spaceId, today, now);
    return w.hours !== null && w.over ? [{ spaceId, over: w.over, hours: w.hours }] : [];
  });
}
