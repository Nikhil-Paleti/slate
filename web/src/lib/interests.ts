// Interests: the things he keeps getting better at, like Rust or
// pickleball. An interest has no space of its own. Its projects, tasks and
// habits carry interest_id and their own space, so the space switch shows
// one side of it. A task in a live project follows the project's interest,
// as the server reads it.

import { colorShades } from 'mica';
import { ownArchived, type ArchiveRows } from './archive';
import { habitHue } from './habits';
import { between } from './order';
import type { Replica } from './replica.svelte';
import { durationOf, isLive } from './time';
import { isNote, type Checkin, type Habit, type Interest, type InterestState, type Project, type Task, type TimeEntry } from './types';
import { compareTasks, projectColor, type SpaceChoice } from './view';

const DAY_MS = 24 * 60 * 60 * 1000;
export const WEEK_MS = 7 * DAY_MS;
/** Weeks in an interest's little bar chart. */
export const WEEKS_SHOWN = 8;
/** An active interest with nothing done in this many days says so. */
export const QUIET_DAYS = 7;

export const STATE_NAMES: Record<InterestState, string> = {
  active: 'Active',
  someday: 'Someday',
  archived: 'Archive',
};

const STATE_ORDER: Record<InterestState, number> = { active: 0, someday: 1, archived: 2 };

export function interestHue(i: Pick<Interest, 'id' | 'color'>): string {
  return habitHue(i);
}

/**
 * The color a project wears: its interest's, so it reads as part of it, or
 * its own when it has none. Text strength, for an icon or a name.
 */
export function projectHue(r: Replica, p: Project): string {
  const interest = p.interest_id ? r.interests.get(p.interest_id) : undefined;
  return interest && !interest.deleted ? colorShades(interestHue(interest)).text : projectColor(p.id);
}

/** Live interests: active first, then someday, then archived, each in his order. */
export function sortedInterests(interests: Iterable<Interest>): Interest[] {
  return [...interests]
    .filter((i) => !i.deleted)
    .sort(
      (a, b) =>
        STATE_ORDER[a.state] - STATE_ORDER[b.state] ||
        (a.position < b.position ? -1 : a.position > b.position ? 1 : 0) ||
        a.created - b.created,
    );
}

/**
 * Projects under each live interest, in the interests' order, then those
 * with no interest (or one that is gone). Interests with no project here
 * are left out; each group keeps the projects' own order.
 */
export function projectsByInterest(
  projects: readonly Project[],
  interests: Iterable<Interest>,
): { interest: Interest | null; projects: Project[] }[] {
  const live = sortedInterests(interests);
  const known = new Set(live.map((i) => i.id));
  const groups: { interest: Interest | null; projects: Project[] }[] = live
    .map((interest) => ({ interest, projects: projects.filter((p) => p.interest_id === interest.id) }))
    .filter((g) => g.projects.length);
  const loose = projects.filter((p) => !p.interest_id || !known.has(p.interest_id));
  if (loose.length) groups.push({ interest: null, projects: loose });
  return groups;
}

export function activeCount(interests: Iterable<Interest>): number {
  let n = 0;
  for (const i of interests) if (!i.deleted && i.state === 'active') n++;
  return n;
}

/** The interest a task sits under: its live project's, else its own. */
export function interestIdOf(t: Task, projects: ReadonlyMap<string, Project>): string | null {
  const p = t.project_id ? projects.get(t.project_id) : undefined;
  if (p && !p.deleted && p.interest_id) return p.interest_id;
  return t.interest_id;
}

function inSpace(spaceId: string | null, space: SpaceChoice, gone: ReadonlySet<string>): boolean {
  if (spaceId === null || gone.has(spaceId)) return false;
  return space === 'all' || spaceId === space;
}

/** What an interest holds and how it's going, in the space showing. */
export interface Facts {
  /** Ids of the spaces its projects, tasks and habits are in, in any space. */
  spaces: string[];
  /** Live projects, open ones first, in his order. */
  projects: Project[];
  /** Live tasks under it, its projects' included. */
  tasks: Task[];
  /** Open tasks with no live project. */
  loose: Task[];
  habits: Habit[];
  openTasks: number;
  doneTasks: number;
  /** The first open task: in progress, then todo, then backlog. */
  next: Task | null;
  /** Time on its tasks in the last 7 days, ms. */
  weekMs: number;
  /** The same by space id. */
  weekBySpace: Map<string, number>;
  /** Time in each of the last 8 weeks, oldest first, ms. */
  weeks: number[];
  totalMs: number;
  /** Newest time entry, finished task or habit check-in, Unix ms. */
  lastActive: number | null;
  /** Days with nothing, for an active interest quiet a week or more. */
  quietDays: number | null;
}

const STATUS_RANK: Record<string, number> = { in_progress: 0, todo: 1, backlog: 2 };

function open(t: Task): boolean {
  return t.status !== 'done' && t.status !== 'canceled';
}

function byPosition<T extends { position: string; created: number }>(a: T, b: T): number {
  return (a.position < b.position ? -1 : a.position > b.position ? 1 : 0) || a.created - b.created;
}

export interface Source {
  projects: ReadonlyMap<string, Project>;
  tasks: Iterable<Task>;
  /** Rows to tell archived work by; archived projects and tasks still count but don't list. */
  archive?: ArchiveRows;
  habits: Iterable<Habit>;
  checkins: Iterable<Checkin>;
  timeentries: Iterable<TimeEntry>;
}

/** Spaces that were deleted: nothing in them shows. */
export function goneSpaces(r: Pick<Replica, 'spaces'>): Set<string> {
  return new Set([...r.spaces.values()].filter((s) => s.deleted).map((s) => s.id));
}

/** Facts for every interest at once, so the page reads each row once. */
export function interestFacts(
  src: Source,
  interests: Interest[],
  space: SpaceChoice,
  now: number,
  gone: ReadonlySet<string> = new Set(),
): Map<string, Facts> {
  const out = new Map<string, Facts>();
  const spaces = new Map<string, Set<string>>();
  for (const i of interests) {
    out.set(i.id, {
      spaces: [],
      projects: [],
      tasks: [],
      loose: [],
      habits: [],
      openTasks: 0,
      doneTasks: 0,
      next: null,
      weekMs: 0,
      weekBySpace: new Map(),
      weeks: Array<number>(WEEKS_SHOWN).fill(0),
      totalMs: 0,
      lastActive: null,
      quietDays: null,
    });
    spaces.set(i.id, new Set());
  }
  const later = (f: Facts, ms: number | null) => {
    if (ms !== null && (f.lastActive === null || ms > f.lastActive)) f.lastActive = ms;
  };

  for (const p of src.projects.values()) {
    const f = p.interest_id ? out.get(p.interest_id) : undefined;
    if (!f || p.deleted || p.space_id === null || gone.has(p.space_id)) continue;
    spaces.get(p.interest_id!)!.add(p.space_id);
    if (inSpace(p.space_id, space, gone) && p.archived_at == null) f.projects.push(p);
  }

  const taskInterest = new Map<string, { id: string; space: string | null }>();
  for (const t of src.tasks) {
    if (t.deleted) continue;
    const id = interestIdOf(t, src.projects);
    const f = id ? out.get(id) : undefined;
    if (!f || t.space_id === null || gone.has(t.space_id)) continue;
    spaces.get(id!)!.add(t.space_id);
    // A note brings its interest into its space, but is no work.
    if (isNote(t)) continue;
    taskInterest.set(t.id, { id: id!, space: t.space_id });
    later(f, t.completed);
    if (!inSpace(t.space_id, space, gone)) continue;
    // Archived work, or work in an archived project, counts but doesn't list.
    const project = t.project_id ? src.projects.get(t.project_id) : undefined;
    if (src.archive && (ownArchived(t, src.archive) || (project && project.archived_at != null))) {
      if (t.status === 'done') f.doneTasks++;
      continue;
    }
    f.tasks.push(t);
    if (open(t)) f.openTasks++;
    else if (t.status === 'done') f.doneTasks++;
  }

  const habitInterest = new Map<string, string>();
  for (const h of src.habits) {
    const f = h.interest_id ? out.get(h.interest_id) : undefined;
    if (!f || h.deleted || h.space_id === null || gone.has(h.space_id)) continue;
    spaces.get(h.interest_id!)!.add(h.space_id);
    habitInterest.set(h.id, h.interest_id!);
    if (inSpace(h.space_id, space, gone) && !h.archived) f.habits.push(h);
  }
  for (const c of src.checkins) {
    const id = c.habit_id ? habitInterest.get(c.habit_id) : undefined;
    if (id && !c.deleted && c.count > 0) later(out.get(id)!, c.updated);
  }

  for (const e of src.timeentries) {
    if (!isLive(e)) continue;
    const at = taskInterest.get(e.task_id!);
    if (!at) continue;
    const f = out.get(at.id)!;
    later(f, e.started_at);
    if (!inSpace(at.space, space, gone)) continue;
    const ms = durationOf(e, now);
    f.totalMs += ms;
    const back = Math.floor((now - e.started_at!) / WEEK_MS);
    if (back < 0) continue;
    if (back < WEEKS_SHOWN) {
      const k = WEEKS_SHOWN - 1 - back;
      f.weeks[k] = (f.weeks[k] ?? 0) + ms;
    }
    if (back === 0) {
      f.weekMs += ms;
      f.weekBySpace.set(at.space!, (f.weekBySpace.get(at.space!) ?? 0) + ms);
    }
  }

  for (const i of interests) {
    const f = out.get(i.id)!;
    f.spaces = [...spaces.get(i.id)!];
    f.projects.sort((a, b) => Number(!openProject(a)) - Number(!openProject(b)) || byPosition(a, b));
    f.habits.sort(byPosition);
    const projectLive = (t: Task) => {
      const p = t.project_id ? src.projects.get(t.project_id) : undefined;
      return !!p && !p.deleted;
    };
    const openOnes = f.tasks
      .filter(open)
      .sort((a, b) => (STATUS_RANK[a.status] ?? 3) - (STATUS_RANK[b.status] ?? 3) || byPosition(a, b));
    f.next = openOnes[0] ?? null;
    f.loose = openOnes.filter((t) => !projectLive(t));
    if (i.state === 'active') {
      const since = f.lastActive ?? i.created;
      const days = Math.floor((now - since) / DAY_MS);
      f.quietDays = since > 0 && days >= QUIET_DAYS ? days : null;
    }
  }
  return out;
}

/** One project's open tasks on an interest's page; no project is the loose ones. */
export interface TaskGroup {
  project: Project | null;
  tasks: Task[];
}

/**
 * An interest's open tasks grouped by project, in the order its projects
 * show, with the loose ones last. A project with nothing open still shows,
 * so it can take a task.
 */
export function taskGroups(f: Facts): TaskGroup[] {
  const byProject = new Map<string, Task[]>();
  const loose: Task[] = [];
  const shown = new Set(f.projects.map((p) => p.id));
  for (const t of f.tasks) {
    if (!open(t)) continue;
    if (t.project_id && shown.has(t.project_id)) {
      const list = byProject.get(t.project_id) ?? [];
      list.push(t);
      byProject.set(t.project_id, list);
    } else loose.push(t);
  }
  const groups: TaskGroup[] = f.projects
    .filter((p) => openProject(p) || byProject.has(p.id))
    .map((p) => ({ project: p, tasks: (byProject.get(p.id) ?? []).sort(compareTasks) }));
  if (loose.length) groups.push({ project: null, tasks: loose.sort(compareTasks) });
  return groups;
}

function openProject(p: Project): boolean {
  return p.status !== 'done' && p.status !== 'canceled';
}

/** A new interest goes to Someday unless he asks for active. */
export function createInterest(
  r: Replica,
  interests: Iterable<Interest>,
  name: string,
  why = '',
  active = false,
): { id: string; state: InterestState } | null {
  const n = name.trim();
  if (!n) return null;
  const all = [...interests].filter((i) => !i.deleted);
  const state: InterestState = active ? 'active' : 'someday';
  const last =
    all
      .map((i) => i.position)
      .sort()
      .at(-1) ?? '';
  const id = r.create('interest', {
    name: n,
    why: why.trim(),
    state,
    deleted: false,
    position: between(last, null) ?? '',
  });
  return { id, state };
}

/**
 * Moves an interest to a state. Nothing caps how many are active: his
 * hours do, and the week meters warn when a budget goes past them.
 */
export function setInterestState(r: Replica, i: Interest, state: InterestState): void {
  if (i.state !== state) r.edit('interest', i.id, { state });
}

export function editInterest(
  r: Replica,
  i: Interest,
  fields: Partial<Pick<Interest, 'name' | 'why' | 'notes' | 'color' | 'icon'>>,
): void {
  const changed: Partial<Interest> = {};
  for (const [k, v] of Object.entries(fields) as [keyof Interest, string][]) {
    const value = k === 'name' || k === 'why' ? v.trim() : v;
    if (k === 'name' && !value) continue;
    if (i[k] !== value) (changed as Record<string, unknown>)[k] = value;
  }
  r.edit('interest', i.id, changed);
}

/** Minutes in a week: the most a budget can be. */
export const WEEK_MINUTES = 7 * 24 * 60;

/**
 * Sets an interest's minutes a week in one space, or clears them (null or
 * 0). Written the way the server keeps it: no empty spaces, and null once
 * none are left. False when it's more than a week holds.
 */
export function setBudget(r: Replica, i: Interest, spaceId: string, minutes: number | null): boolean {
  if (minutes !== null && (minutes < 0 || minutes > WEEK_MINUTES)) return false;
  // From the replica, not `i`: two spaces set in a row must both land.
  const now = r.interests.get(i.id)?.budget ?? null;
  const next = { ...(now ?? {}) };
  if (minutes) next[spaceId] = minutes;
  else delete next[spaceId];
  const budget = Object.keys(next).length ? next : null;
  if (JSON.stringify(budget) !== JSON.stringify(now)) r.edit('interest', i.id, { budget });
  return true;
}

/** An interest's minutes a week across every space it has a budget in. */
export function budgetTotal(i: Interest): number {
  return Object.values(i.budget ?? {}).reduce((a, b) => a + b, 0);
}

/**
 * An interest's budget in ms a week where it's shown: one space's, or every
 * space's added up under All. Undefined when it has none there, so charts
 * draw no limit rather than a made-up one.
 */
export function budgetIn(i: Interest, space: string): number | undefined {
  const minutes = space === 'all' ? budgetTotal(i) : (i.budget?.[space] ?? 0);
  return minutes ? minutes * 60_000 : undefined;
}

/** Hours and minutes the way the cards say them: 0h, 45m, 3h, 3h 20m. */
export function hoursText(ms: number): string {
  const m = Math.round(ms / 60_000);
  if (m <= 0) return '0h';
  if (m < 60) return `${m}m`;
  const h = Math.floor(m / 60);
  return m % 60 ? `${h}h ${m % 60}m` : `${h}h`;
}

/** Choices for an interest picker: None, then live interests not archived, keeping the current one. */
export function interestOptions(
  interests: Iterable<Interest>,
  current: string | null = null,
): { value: string | null; label: string; hint?: string }[] {
  const shown = sortedInterests(interests).filter((i) => i.state !== 'archived' || i.id === current);
  return [
    { value: null, label: 'None' },
    ...shown.map((i) => ({
      value: i.id as string | null,
      label: i.name,
      hint: i.state === 'active' ? undefined : STATE_NAMES[i.state],
    })),
  ];
}

/** Puts a task, project or habit under an interest, or under none. */
export function setInterest(
  r: Replica,
  entity: 'task' | 'project' | 'habit',
  row: { id: string; interest_id: string | null },
  interestId: string | null,
): void {
  if (row.interest_id !== interestId) r.edit(entity, row.id, { interest_id: interestId });
}
