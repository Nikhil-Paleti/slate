// Edits the screens make to tasks, each a few fields at once. They go
// through the replica, so they show at once and sync in the background.

import { closedStatus } from './archive';
import { inNothing } from './areas';
import { between, placeAt } from './order';
import type { Replica } from './replica.svelte';
import { isClock } from './settings';
import { runningEntries, startTimer, stopTask } from './time';
import { isNote, type Habit, type Task, type TaskKind, type TaskStatus, type Priority, type Project, type ProjectStatus, type Schedule } from './types';
import type { Column } from './view';

export function setStatus(r: Replica, i: Task, status: TaskStatus, now = r.clock.now()): void {
  if (i.status === status) return;
  const was = i.status;
  // Reopening archived work brings it back, as the server does.
  const reopened = closedStatus(was) && !closedStatus(status) && i.archived_at != null;
  r.edit('task', i.id, reopened ? { status, archived_at: null } : { status });
  timeWithStatus(r, i.id, was, status, now);
}

/** Archives a task or note: it leaves lists but stays editable and searchable. */
export function archiveTask(r: Replica, i: Task, now = Date.now()): void {
  if (i.archived_at == null) r.edit('task', i.id, { archived_at: now });
}

/** Brings an archived task or note back. */
export function unarchiveTask(r: Replica, i: Task): void {
  if (i.archived_at != null) r.edit('task', i.id, { archived_at: null });
}

/** Archives a project, and with it everything in it. */
export function archiveProject(r: Replica, p: Project, now = Date.now()): void {
  if (p.archived_at == null) r.edit('project', p.id, { archived_at: now });
}

/** Brings an archived project back, with what it took along. */
export function unarchiveProject(r: Replica, p: Project): void {
  if (p.archived_at != null) r.edit('project', p.id, { archived_at: null });
}

/**
 * The timer follows a status change: moving a task to In progress starts
 * its timer beside any others, and Done or Canceled stops its timer if it
 * runs. Other moves leave timers alone.
 */
export function timeWithStatus(r: Replica, taskId: string, was: TaskStatus, status: TaskStatus, now: number): void {
  if (was === status) return;
  if (status === 'in_progress') startTimer(r, taskId, now);
  else if (status === 'done' || status === 'canceled') stopTask(r, taskId, now);
}

/**
 * Makes a task a note or a note a task. A note takes no subtasks, parent or
 * timer, as on the server, so those come back as the reason it can't.
 * A note is open or done: one in the backlog or under way becomes Todo.
 */
export function setKind(r: Replica, i: Task, kind: TaskKind): string | null {
  if ((i.kind ?? 'task') === kind) return null;
  if (kind === 'note') {
    if (inNothing(i, r)) return 'A note needs a topic or an area: give it one first.';
    if (i.parent_id) return 'A subtask can’t be a note.';
    for (const t of r.tasks.values()) {
      if (t.parent_id === i.id && !t.deleted) return 'A task with subtasks can’t be a note.';
    }
    if (runningEntries(r.timeentries.values()).some((e) => e.task_id === i.id)) {
      return 'Stop its timer first: a note takes no timer.';
    }
    const status = i.status === 'backlog' || i.status === 'in_progress' ? 'todo' : i.status;
    r.edit('task', i.id, status === i.status ? { kind } : { kind, status });
  } else {
    r.edit('task', i.id, { kind });
  }
  return null;
}

export function setPriority(r: Replica, i: Task, priority: Priority): void {
  if (i.priority !== priority) r.edit('task', i.id, { priority });
}

export function setDue(r: Replica, i: Task, due: string | null): void {
  if (i.due !== due) r.edit('task', i.id, { due });
}

export function setDoOn(r: Replica, i: Task, doOn: string | null): void {
  if (i.do_on === doOn) return;
  // A time means nothing without its day, so clearing the day clears it too.
  r.edit('task', i.id, doOn === null && i.do_at !== null ? { do_on: null, do_at: null } : { do_on: doOn });
}

/**
 * Plans every task in `tasks` for `day`, keeping their times, and returns
 * an undo that puts each one's day back.
 */
export function planFor(r: Replica, tasks: readonly Task[], day: string): () => void {
  const was = tasks.filter((i) => i.do_on !== day).map((i) => [i.id, i.do_on] as const);
  for (const [id] of was) r.edit('task', id, { do_on: day });
  return () => {
    for (const [id, doOn] of was) r.edit('task', id, { do_on: doOn });
  };
}

/**
 * Sets or clears the time he means to work on it. A time with no day yet
 * plans it for `today`. False for a time the server won't take.
 */
export function setDoAt(r: Replica, i: Task, at: string | null, today: string): boolean {
  if (at !== null && !isClock(at)) return false;
  if (at !== null && i.do_on === null) r.edit('task', i.id, { do_on: today, do_at: at });
  else if (i.do_at !== at) r.edit('task', i.id, { do_at: at });
  return true;
}

/**
 * Plans a task for a day at a time (or all day, with no time), as when its
 * block is dragged on the calendar, and returns an undo that puts its day
 * and time back.
 */
export function planAt(r: Replica, i: Task, date: string, at: string | null): () => void {
  const was = { do_on: i.do_on, do_at: i.do_at };
  if (i.do_on !== date || i.do_at !== at) r.edit('task', i.id, { do_on: date, do_at: at });
  return () => r.edit('task', i.id, was);
}

/** The longest estimate the server takes, in minutes: a month of days. */
export const MAX_ESTIMATE = 60 * 24 * 31;

/** Sets or clears an estimate; false when it's longer than the server takes. */
export function setEstimate(r: Replica, i: Task, minutes: number | null): boolean {
  if (minutes !== null && (minutes < 1 || minutes > MAX_ESTIMATE)) return false;
  if (i.estimate !== minutes) r.edit('task', i.id, { estimate: minutes });
  return true;
}

export function toggleLabel(r: Replica, i: Task, labelId: string): void {
  const labels = i.labels.includes(labelId) ? i.labels.filter((l) => l !== labelId) : [...i.labels, labelId];
  r.edit('task', i.id, { labels });
}

export function setProject(r: Replica, i: Task, projectId: string | null): void {
  if (i.project_id !== projectId) r.edit('task', i.id, { project_id: projectId });
}

export function rename(r: Replica, i: Task, title: string): void {
  const t = title.trim();
  if (t && t !== i.title) r.edit('task', i.id, { title: t });
}

export function describe(r: Replica, i: Task, description: string): void {
  if (description !== i.description) r.edit('task', i.id, { description });
}

/**
 * Moves a task, and its subtasks, to another space. The project and
 * labels belong to the old space, so they come off; the server gives each
 * a new number there.
 */
export function moveToSpace(r: Replica, i: Task, spaceId: string): void {
  if (i.space_id === spaceId) return;
  const keep = (labels: string[]) => labels.filter((l) => r.labels.get(l)?.space_id !== i.space_id);
  const move = (x: Task) =>
    r.edit('task', x.id, {
      space_id: spaceId,
      project_id: null,
      labels: keep(x.labels),
    });
  move(i);
  for (const kid of r.tasks.values()) {
    if (kid.parent_id === i.id && kid.space_id === i.space_id && !kid.deleted) move(kid);
  }
}

/** A new subtask under `parent`, in its space and project. Only one level deep. */
export function addSubtask(r: Replica, parent: Task, title: string): string | null {
  const t = title.trim();
  if (!t || parent.parent_id || isNote(parent) || !parent.space_id) return null;
  return r.create('task', {
    space_id: parent.space_id,
    project_id: parent.project_id,
    parent_id: parent.id,
    title: t,
    status: 'todo',
  });
}

export function remove(r: Replica, i: Task): void {
  r.edit('task', i.id, { deleted: true });
}

export function restore(r: Replica, i: Task): void {
  r.edit('task', i.id, { deleted: false });
}

/**
 * Drops a card into a board column at `index` (counted among the column's
 * other cards): sets the column's status or priority, and the order.
 */
export function moveCard(r: Replica, col: Column, i: Task, index: number, now = r.clock.now()): void {
  const was = i.status;
  const fields: Partial<Task> = {};
  if (col.status !== undefined && i.status !== col.status) fields.status = col.status;
  if (col.priority !== undefined && i.priority !== col.priority) fields.priority = col.priority;
  for (const [id, position] of placeAt(col.tasks, i.id, index)) {
    if (id === i.id) fields.position = position;
    else r.edit('task', id, { position });
  }
  if (Object.keys(fields).length) r.edit('task', i.id, fields);
  if (fields.status) timeWithStatus(r, i.id, was, fields.status, now);
}

/**
 * Moves a note dragged in a notes list: to `index` among the other notes of
 * the group it's dropped in, or to that group's end with no index (dropped
 * on its header). Dropped in Done it's put away; dropped back in Notes it's
 * open again, as Todo.
 */
export function moveNote(
  r: Replica,
  notes: { open: Task[]; done: Task[] },
  note: Task,
  to: 'open' | 'done',
  index?: number,
): void {
  const fields: Partial<Task> = {};
  const done = note.status === 'done' || note.status === 'canceled';
  if (to === 'done' && !done) fields.status = 'done';
  if (to === 'open' && done) fields.status = 'todo';
  const list = notes[to].filter((t) => t.id !== note.id);
  for (const [id, position] of placeAt(list, note.id, index ?? list.length)) {
    if (id === note.id) fields.position = position;
    else r.edit('task', id, { position });
  }
  if (Object.keys(fields).length) r.edit('task', note.id, fields);
}

/** The key of a group of open notes in a list, by its project; the done ones are `done`. */
export const noteGroupKey = (projectId: string | null | undefined) => `open:${projectId ?? ''}`;

/**
 * Drops a note where a drag let it go: at a place in its own group, or in
 * Done. A note stays in its project, so another project's group doesn't
 * take it. False when nothing moved.
 */
export function dropNote(
  r: Replica,
  groups: readonly { project: Project | null; notes: Task[] }[],
  done: Task[],
  note: Task,
  to: string,
  index?: number,
): boolean {
  if (to === 'done') {
    moveNote(r, { open: [], done }, note, 'done', index);
    return true;
  }
  const own = groups.some((g) => g.project?.id === note.project_id) ? note.project_id : null;
  const into = groups.find((g) => noteGroupKey(g.project?.id) === to);
  if (!into || (into.project?.id ?? null) !== own) return false;
  moveNote(r, { open: into.notes, done: [] }, note, 'open', index);
  return true;
}

/** A new project at the end of its space's list. */
export function createProject(r: Replica, spaceId: string, name: string, after: Project[]): string | null {
  const n = name.trim();
  if (!n) return null;
  const last = after.filter((p) => p.space_id === spaceId).at(-1)?.position ?? '';
  return r.create('project', { space_id: spaceId, name: n, status: 'active', position: between(last, null) ?? '' });
}

export function setProjectStatus(r: Replica, p: Project, status: ProjectStatus): void {
  if (p.status === status) return;
  const reopened = closedStatus(p.status) && !closedStatus(status) && p.archived_at != null;
  r.edit('project', p.id, reopened ? { status, archived_at: null } : { status });
}

/** Renames and re-describes a project; a blank name keeps the old one. */
export function editProject(r: Replica, p: Project, name: string, description: string): void {
  const fields: Partial<Project> = {};
  const n = name.trim();
  if (n && n !== p.name) fields.name = n;
  if (description !== p.description) fields.description = description;
  if (Object.keys(fields).length) r.edit('project', p.id, fields);
}

/** Deletes a project. Its tasks keep their link, so restoring brings it all back. */
export function removeProject(r: Replica, p: Project): void {
  r.edit('project', p.id, { deleted: true });
}

export function restoreProject(r: Replica, p: Project): void {
  r.edit('project', p.id, { deleted: false });
}

/** A new habit at the end of its space's list, counting from `today`. */
export function createHabit(
  r: Replica,
  spaceId: string,
  name: string,
  schedule: Schedule,
  target: number,
  today: string,
  after: Habit[],
  look: { color: string; icon: string } = { color: '', icon: '' },
): string | null {
  const n = name.trim();
  if (!n) return null;
  const last = after
    .filter((h) => h.space_id === spaceId)
    .map((h) => h.position)
    .sort()
    .at(-1);
  return r.create('habit', {
    space_id: spaceId,
    name: n,
    schedule,
    target: Math.min(Math.max(Math.round(target) || 1, 1), 99),
    starts: today,
    position: between(last ?? '', null) ?? '',
    color: look.color,
    icon: look.icon,
  });
}

/** Changes a habit's fields, sending only the ones that differ. */
export function editHabit(r: Replica, h: Habit, fields: Partial<Habit>): void {
  const changed: Partial<Habit> = {};
  for (const [k, v] of Object.entries(fields) as [keyof Habit, unknown][]) {
    if (JSON.stringify(h[k]) !== JSON.stringify(v)) (changed as Record<string, unknown>)[k] = v;
  }
  if (Object.keys(changed).length) r.edit('habit', h.id, changed);
}
