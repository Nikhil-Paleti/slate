// Edits the screens make to tasks, each a few fields at once. They go
// through the replica, so they show at once and sync in the background.

import { closedStatus } from './archive';
import { addDays } from './habits';
import { between, placeAt } from './order';
import { onDay, planSpan, startOn } from './plan';
import type { Replica } from './replica.svelte';
import { isClock } from './settings';
import { isNote, type Habit, type Task, type TaskStatus, type Priority, type Topic, type TopicStatus, type Schedule } from './types';
import { daysBetween, type Column } from './view';

/** Sets a task's status. A note given one is a task. */
export function setStatus(r: Replica, i: Task, status: TaskStatus | null): void {
  if (i.status === status) return;
  // Reopening archived work brings it back, as the server does.
  const reopened = closedStatus(i.status) && !closedStatus(status) && i.archived_at != null;
  r.edit('task', i.id, reopened ? { status, archived_at: null } : { status });
}

/** Archives a task or note: it leaves lists but stays editable and searchable. */
export function archiveTask(r: Replica, i: Task, now = Date.now()): void {
  if (i.archived_at == null) r.edit('task', i.id, { archived_at: now });
}

/** Brings an archived task or note back. */
export function unarchiveTask(r: Replica, i: Task): void {
  if (i.archived_at != null) r.edit('task', i.id, { archived_at: null });
}

/**
 * Makes a task a note by taking its status away; its estimate, days and
 * time stay. A note takes no subtasks and isn't one, as on the server, so
 * those come back as the reason it can't.
 */
export function makeNote(r: Replica, i: Task): string | null {
  if (isNote(i)) return null;
  if (i.parent_id) return 'A subtask can’t be a note.';
  for (const t of r.tasks.values()) {
    if (t.parent_id === i.id && !t.deleted) return 'A task with subtasks can’t be a note.';
  }
  setStatus(r, i, null);
  return null;
}

export function setPriority(r: Replica, i: Task, priority: Priority): void {
  if (i.priority !== priority) r.edit('task', i.id, { priority });
}

export function setDue(r: Replica, i: Task, due: string | null): void {
  if (i.due !== due) r.edit('task', i.id, { due });
}

/** Writes the fields that differ from the task's own. */
function change(r: Replica, i: Task, fields: Partial<Task>): void {
  const changed = Object.entries(fields).filter(([k, v]) => i[k as keyof Task] !== v);
  if (changed.length) r.edit('task', i.id, Object.fromEntries(changed));
}

/**
 * Sets a task's day, or its first when it takes several: the last moves
 * along. A time and a last day mean nothing without it, so clearing it
 * clears them too.
 */
export function setDoOn(r: Replica, i: Task, doOn: string | null): void {
  if (i.do_on !== doOn) change(r, i, startOn(i, doOn));
}

/** Sets the last day of a task that takes several. None, or one that isn't after the first, makes it a task of one day. */
export function setDoUntil(r: Replica, i: Task, day: string | null): void {
  change(r, i, { do_until: day !== null && i.do_on !== null && day > i.do_on ? day : null });
}

/**
 * Plans every task in `tasks` for `day`, keeping their times, and returns
 * an undo that puts each one's days back. One that takes several days goes
 * on until `day` when that's past its last, and stays as it is when it's one
 * of its days already.
 */
export function planFor(r: Replica, tasks: readonly Task[], day: string): () => void {
  return r.withUndo(() => {
    for (const i of tasks) {
      const span = planSpan(i);
      if (span && onDay(span, day)) continue;
      const several = span && span.to > span.from;
      change(r, i, several && day > span.to ? { do_until: day } : startOn(i, day));
    }
  });
}

/**
 * Sets or clears the time he means to work on it. A time with no day yet
 * plans it for `today`. False for a time the server won't take.
 */
export function setDoAt(r: Replica, i: Task, at: string | null, today: string): boolean {
  if (at !== null && !isClock(at)) return false;
  if (at !== null && i.do_on === null) change(r, i, { ...startOn(i, today), do_at: at });
  else if (i.do_at !== at) r.edit('task', i.id, { do_at: at });
  return true;
}

/**
 * Plans a task for a day at a time (or all day, with no time), as when its
 * block is dragged on the calendar, and returns an undo that puts its days
 * and time back. `from` is the day it was dragged from: a task that takes
 * several moves by as many days.
 */
export function planAt(r: Replica, i: Task, date: string, at: string | null, from = i.do_on): () => void {
  const first = i.do_on !== null && from !== null ? addDays(i.do_on, daysBetween(from, date)) : date;
  return r.withUndo(() => change(r, i, { ...startOn(i, first), do_at: at }));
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

export function setTopic(r: Replica, i: Task, topicId: string | null): void {
  if (i.topic_id !== topicId) r.edit('task', i.id, { topic_id: topicId });
}

export function rename(r: Replica, i: Task, title: string): void {
  const t = title.trim();
  if (t && t !== i.title) r.edit('task', i.id, { title: t });
}

export function describe(r: Replica, i: Task, description: string): void {
  if (description !== i.description) r.edit('task', i.id, { description });
}

/** A new subtask under `parent`, in its topic. Only one level deep. */
export function addSubtask(r: Replica, parent: Task, title: string): string | null {
  const t = title.trim();
  if (!t || parent.parent_id || isNote(parent)) return null;
  return r.create('task', {
    topic_id: parent.topic_id,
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
 * other cards): sets the column's status or priority, and the order. Among
 * the notes it becomes one, and a note dropped by a priority becomes a task
 * to do. Returns why it can't, if so.
 */
export function moveCard(r: Replica, col: Column, i: Task, index: number): string | null {
  const why = col.note ? makeNote(r, i) : null;
  if (why) return why;
  const fields: Partial<Task> = {};
  if (col.status !== undefined && i.status !== col.status) fields.status = col.status;
  if (col.priority !== undefined && i.priority !== col.priority) fields.priority = col.priority;
  if (col.priority !== undefined && isNote(i)) fields.status = 'todo';
  for (const [id, position] of placeAt(col.tasks, i.id, index)) {
    if (id === i.id) fields.position = position;
    else r.edit('task', id, { position });
  }
  if (Object.keys(fields).length) r.edit('task', i.id, fields);
  return null;
}

/** A new topic at the end of the list. */
export function newTopic(r: Replica, name: string, after: Topic[]): string | null {
  const n = name.trim();
  if (!n) return null;
  const last = after.at(-1)?.position ?? '';
  return r.create('topic', { name: n, status: 'active', position: between(last, null) ?? '' });
}

export function setTopicStatus(r: Replica, p: Topic, status: TopicStatus): void {
  if (p.status === status) return;
  const reopened = closedStatus(p.status) && !closedStatus(status) && p.archived_at != null;
  r.edit('topic', p.id, reopened ? { status, archived_at: null } : { status });
}

/** Renames and re-describes a topic; a blank name keeps the old one. */
export function editTopic(r: Replica, p: Topic, name: string, description: string): void {
  const fields: Partial<Topic> = {};
  const n = name.trim();
  if (n && n !== p.name) fields.name = n;
  if (description !== p.description) fields.description = description;
  if (Object.keys(fields).length) r.edit('topic', p.id, fields);
}

/** Deletes a topic. Its tasks keep their link, so restoring brings it all back. */
export function removeTopic(r: Replica, p: Topic): void {
  r.edit('topic', p.id, { deleted: true });
}

export function restoreTopic(r: Replica, p: Topic): void {
  r.edit('topic', p.id, { deleted: false });
}

/** A new habit at the end of the list, counting from `today`. */
export function createHabit(
  r: Replica,
  name: string,
  schedule: Schedule,
  target: number,
  today: string,
  after: Habit[],
  icon = '',
): string | null {
  const n = name.trim();
  if (!n) return null;
  const last = after
    .map((h) => h.position)
    .sort()
    .at(-1);
  return r.create('habit', {
    name: n,
    schedule,
    target: Math.min(Math.max(Math.round(target) || 1, 1), 99),
    starts: today,
    position: between(last ?? '', null) ?? '',
    icon,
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
