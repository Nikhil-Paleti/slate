// Spaces: the things he keeps getting better at, like Rust or
// pickleball. A space's topics, tasks and habits carry its id. A task in a
// live topic follows the topic's space, as the server reads it.

import { ownArchived, type ArchiveRows } from './archive';
import { between } from './order';
import type { Replica } from './replica.svelte';
import { taskSpaces, topicSpaces, type SpaceRows } from './space-items';
import { durationOf, isLive } from './time';
import { isNote, type Checkin, type Habit, type Space, type SpaceState, type Topic, type Task, type TimeEntry } from './types';

const DAY_MS = 24 * 60 * 60 * 1000;
export const WEEK_MS = 7 * DAY_MS;
/** Weeks in a space's little bar chart. */
export const WEEKS_SHOWN = 8;
/** An active space with nothing done in this many days says so. */
export const QUIET_DAYS = 7;

export const STATE_NAMES: Record<SpaceState, string> = {
  active: 'Active',
  someday: 'Someday',
  archived: 'Closed',
};

const STATE_ORDER: Record<SpaceState, number> = { active: 0, someday: 1, archived: 2 };

/** Live spaces: active first, then someday, then archived, each in his order. */
export function sortedSpaces(spaces: Iterable<Space>): Space[] {
  return [...spaces]
    .filter((i) => !i.deleted)
    .sort(
      (a, b) =>
        STATE_ORDER[a.state] - STATE_ORDER[b.state] ||
        (a.position < b.position ? -1 : a.position > b.position ? 1 : 0) ||
        a.created - b.created,
    );
}

/**
 * Topics under each live space they're in, in the spaces' order,
 * then those with none. Spaces with no topic here are left out; each
 * group keeps the topics' own order.
 */
export function topicsBySpace(
  topics: readonly Topic[],
  r: SpaceRows,
): { space: Space | null; topics: Topic[] }[] {
  const spaces = new Map(topics.map((p) => [p.id, topicSpaces(p, r).map((i) => i.id)]));
  const live = sortedSpaces(r.spaces.values());
  const groups: { space: Space | null; topics: Topic[] }[] = live
    .map((space) => ({ space, topics: topics.filter((p) => spaces.get(p.id)!.includes(space.id)) }))
    .filter((g) => g.topics.length);
  const loose = topics.filter((p) => !spaces.get(p.id)!.length);
  if (loose.length) groups.push({ space: null, topics: loose });
  return groups;
}

/** The space a task's time counts for: its main one. */
export function spaceIdOf(t: Task, r: SpaceRows): string | null {
  return taskSpaces(t, r)[0]?.id ?? null;
}

/** What a space holds and how it's going. */
export interface Facts {
  /** Live topics, open ones first, in his order. */
  topics: Topic[];
  /** Live tasks under it, its topics' included. */
  tasks: Task[];
  /** Open tasks it holds itself: with no live topic, or one that isn't under it. */
  loose: Task[];
  habits: Habit[];
  openTasks: number;
  doneTasks: number;
  /** The first open task: in progress, then todo, then backlog. */
  next: Task | null;
  /** Time on its tasks in the last 7 days, ms. */
  weekMs: number;
  /** Time in each of the last 8 weeks, oldest first, ms. */
  weeks: number[];
  totalMs: number;
  /** Newest time entry, finished task or habit check-in, Unix ms. */
  lastActive: number | null;
  /** Days with nothing, for an active space quiet a week or more. */
  quietDays: number | null;
}

const STATUS_RANK: Record<string, number> = { in_progress: 0, todo: 1, backlog: 2 };

function open(t: Task): boolean {
  return t.status !== 'done' && t.status !== 'canceled';
}

function byPosition<T extends { position: string; created: number }>(a: T, b: T): number {
  return (a.position < b.position ? -1 : a.position > b.position ? 1 : 0) || a.created - b.created;
}

export interface Source extends SpaceRows {
  tasks: Iterable<Task>;
  /** Rows to tell archived work by; archived topics and tasks still count but don't list. */
  archive?: ArchiveRows;
  habits: Iterable<Habit>;
  checkins: Iterable<Checkin>;
  timeentries: Iterable<TimeEntry>;
}

/** Facts for every space at once, so the page reads each row once. */
export function spaceFacts(
  src: Source,
  spaces: Space[],
  now: number,
): Map<string, Facts> {
  const out = new Map<string, Facts>();
  for (const i of spaces) {
    out.set(i.id, {
      topics: [],
      tasks: [],
      loose: [],
      habits: [],
      openTasks: 0,
      doneTasks: 0,
      next: null,
      weekMs: 0,
      weeks: Array<number>(WEEKS_SHOWN).fill(0),
      totalMs: 0,
      lastActive: null,
      quietDays: null,
    });
  }
  const later = (f: Facts, ms: number | null) => {
    if (ms !== null && (f.lastActive === null || ms > f.lastActive)) f.lastActive = ms;
  };

  for (const p of src.topics.values()) {
    if (p.deleted || p.archived_at != null) continue;
    for (const { id } of topicSpaces(p, src)) {
      out.get(id)?.topics.push(p);
    }
  }

  // Each task's main space: its time counts there alone.
  const taskSpace = new Map<string, string>();
  for (const t of src.tasks) {
    // A note is no work.
    if (t.deleted || isNote(t)) continue;
    const ids = taskSpaces(t, src).map((i) => i.id);
    if (ids[0] && out.has(ids[0])) taskSpace.set(t.id, ids[0]);
    const topic = t.topic_id ? src.topics.get(t.topic_id) : undefined;
    for (const id of ids) {
      const f = out.get(id);
      if (!f) continue;
      later(f, t.completed);
      // Archived work, or work in an archived topic, counts but doesn't list.
      if (src.archive && (ownArchived(t, src.archive) || (topic && topic.archived_at != null))) {
        if (t.status === 'done') f.doneTasks++;
        continue;
      }
      f.tasks.push(t);
      if (open(t)) f.openTasks++;
      else if (t.status === 'done') f.doneTasks++;
    }
  }

  const habitSpace = new Map<string, string>();
  for (const h of src.habits) {
    const f = h.space_id ? out.get(h.space_id) : undefined;
    if (!f || h.deleted) continue;
    habitSpace.set(h.id, h.space_id!);
    if (!h.archived) f.habits.push(h);
  }
  for (const c of src.checkins) {
    const id = c.habit_id ? habitSpace.get(c.habit_id) : undefined;
    if (id && !c.deleted && c.count > 0) later(out.get(id)!, c.updated);
  }

  for (const e of src.timeentries) {
    if (!isLive(e)) continue;
    const id = taskSpace.get(e.task_id!);
    if (!id) continue;
    const f = out.get(id)!;
    later(f, e.started_at);
    const ms = durationOf(e);
    f.totalMs += ms;
    const back = Math.floor((now - e.started_at!) / WEEK_MS);
    if (back < 0) continue;
    if (back < WEEKS_SHOWN) {
      const k = WEEKS_SHOWN - 1 - back;
      f.weeks[k] = (f.weeks[k] ?? 0) + ms;
    }
    if (back === 0) f.weekMs += ms;
  }

  for (const i of spaces) {
    const f = out.get(i.id)!;
    f.topics.sort((a, b) => Number(!openTopic(a)) - Number(!openTopic(b)) || byPosition(a, b));
    f.habits.sort(byPosition);
    const throughTopic = (t: Task) => {
      const p = t.topic_id ? src.topics.get(t.topic_id) : undefined;
      return !!p && !p.deleted && topicSpaces(p, src).some((a) => a.id === i.id);
    };
    const openOnes = f.tasks
      .filter(open)
      .sort((a, b) => (STATUS_RANK[a.status!] ?? 3) - (STATUS_RANK[b.status!] ?? 3) || byPosition(a, b));
    f.next = openOnes[0] ?? null;
    f.loose = openOnes.filter((t) => !throughTopic(t));
    if (i.state === 'active') {
      const since = f.lastActive ?? i.created;
      const days = Math.floor((now - since) / DAY_MS);
      f.quietDays = since > 0 && days >= QUIET_DAYS ? days : null;
    }
  }
  return out;
}

function openTopic(p: Topic): boolean {
  return p.status !== 'done' && p.status !== 'canceled';
}

/** A new space goes to Someday unless he asks for active. */
export function createSpace(
  r: Replica,
  spaces: Iterable<Space>,
  name: string,
  why = '',
  active = false,
  notes = '',
): { id: string; state: SpaceState } | null {
  const n = name.trim();
  if (!n) return null;
  const all = [...spaces].filter((i) => !i.deleted);
  const state: SpaceState = active ? 'active' : 'someday';
  const last =
    all
      .map((i) => i.position)
      .sort()
      .at(-1) ?? '';
  const id = r.create('space', {
    name: n,
    why: why.trim(),
    ...(notes.trim() && { notes }),
    state,
    deleted: false,
    position: between(last, null) ?? '',
  });
  return { id, state };
}

/** Moves a space to a state. Any number can be active. */
export function setSpaceState(r: Replica, i: Space, state: SpaceState): void {
  if (i.state !== state) r.edit('space', i.id, { state });
}

export function editSpace(
  r: Replica,
  i: Space,
  fields: Partial<Pick<Space, 'name' | 'why' | 'notes' | 'color' | 'icon'>>,
): void {
  const changed: Partial<Space> = {};
  for (const [k, v] of Object.entries(fields) as [keyof Space, string][]) {
    const value = k === 'name' || k === 'why' ? v.trim() : v;
    if (k === 'name' && !value) continue;
    if (i[k] !== value) (changed as Record<string, unknown>)[k] = value;
  }
  r.edit('space', i.id, changed);
}

/** Hours and minutes the way the cards say them: 0h, 45m, 3h, 3h 20m. */
export function hoursText(ms: number): string {
  const m = Math.round(ms / 60_000);
  if (m <= 0) return '0h';
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  return m % 60 ? `${h}h ${m % 60}m` : `${h}h`;
}

/** Choices for a space picker: None, then live spaces not archived, keeping the current one. */
export function spaceOptions(
  spaces: Iterable<Space>,
  current: string | null = null,
): { value: string | null; label: string; hint?: string }[] {
  const shown = sortedSpaces(spaces).filter((i) => i.state !== 'archived' || i.id === current);
  return [
    { value: null, label: 'None' },
    ...shown.map((i) => ({
      value: i.id as string | null,
      label: i.name,
      hint: i.state === 'active' ? undefined : STATE_NAMES[i.state],
    })),
  ];
}

/** Puts a task, topic or habit under a space, or under none. */
export function setSpace(
  r: Replica,
  entity: 'task' | 'topic' | 'habit',
  row: { id: string; space_id: string | null },
  spaceId: string | null,
): void {
  if (row.space_id !== spaceId) r.edit(entity, row.id, { space_id: spaceId });
}
