// What the screens show, worked out from the replica: which tasks a view
// holds, how they group and sort, and the small labels on each row. Plain
// functions, so they're easy to test and cheap to rerun.

import { closedStatus } from './archive';
import type { AgentEdit } from './persist';
import type { Span } from './plan';
import { taskSpaces, type SpaceRows } from './space-items';
import { isNote, isWork, type Task, type Work, type TaskStatus, type Priority, type Topic, type TopicStatus } from './types';

/** Frame groups a topic's list by the frames its cards sit in on its canvas, and topic a space's by its topics. */
export type GroupBy = 'status' | 'priority' | 'frame' | 'topic';

/** A topic's canvas frames in reading order, and the frame each task sits in (null for none). */
export interface FrameKeys {
  frames: { id: string; name: string }[];
  of: (task: Task) => string | null;
}
/** The value a filter has for work with none of a kind: no label, no space, no topic, no date, no status. */
export const NONE = 'none';

/** The key of the notes' group in a list, and of their column on a board. */
export const NOTES = 'notes';

export const STATUS_ORDER: readonly TaskStatus[] = ['in_progress', 'todo', 'backlog', 'done', 'canceled'];
export const STATUS_NAMES: Record<TaskStatus, string> = {
  backlog: 'Backlog',
  todo: 'Todo',
  in_progress: 'In progress',
  done: 'Done',
  canceled: 'Canceled',
};

/** Urgent first, no priority last. */
export const PRIORITY_ORDER: readonly Priority[] = [1, 2, 3, 4, 0];
export const PRIORITY_NAMES: Record<Priority, string> = {
  0: 'No priority',
  1: 'Urgent',
  2: 'High',
  3: 'Medium',
  4: 'Low',
};

export const TOPIC_STATUS_NAMES: Record<TopicStatus, string> = {
  planned: 'Planned',
  active: 'Active',
  paused: 'Paused',
  done: 'Done',
  canceled: 'Canceled',
};

/** Text for a place that holds one line, however it was typed or pasted. */
export function oneLine(text: string): string {
  return text.replace(/\s*[\r\n]+\s*/g, ' ');
}

export function isClosed(i: Task): boolean {
  return i.status === 'done' || i.status === 'canceled';
}

/** Today as YYYY-MM-DD on this device's calendar. */
export function today(now = new Date()): string {
  return isoDate(now);
}

export function isoDate(d: Date): string {
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${d.getFullYear()}-${m}-${day}`;
}

/** Whole days from `from` to `to`, both YYYY-MM-DD. */
export function daysBetween(from: string, to: string): number {
  const a = Date.UTC(+from.slice(0, 4), +from.slice(5, 7) - 1, +from.slice(8, 10));
  const b = Date.UTC(+to.slice(0, 4), +to.slice(5, 7) - 1, +to.slice(8, 10));
  return Math.round((b - a) / 86_400_000);
}

export interface Due {
  text: string;
  /** Overdue or due today, and still open. */
  urgent: boolean;
}

/** Days either side of today a date shows its day without the year. */
const NEAR_DAYS = 180;

/**
 * "Today", "Tomorrow", "Yesterday", "Dec 10" within about six months, or
 * "Dec 2025" further off, short enough for the list's Due column.
 */
export function dueLabel(i: Task, now = new Date()): Due | null {
  if (!i.due) return null;
  return { text: nearDay(i.due, now), urgent: i.due <= today(now) && !isClosed(i) };
}

/**
 * The day it's planned for, written the same, or the days it takes, like
 * "Dec 23 – 25"; urgent once the last is past and it's still open.
 */
export function planLabel(i: Task, days: Span | null, now = new Date()): Due | null {
  if (!days) return null;
  return { text: days.to > days.from ? spanLabel(days) : nearDay(days.from, now), urgent: days.to < today(now) && !isClosed(i) };
}

/** "Dec 23 – 25", or "Dec 30 – Jan 2". */
export function spanLabel({ from, to }: Span): string {
  const day = (d: string, opts: Intl.DateTimeFormatOptions) => new Date(`${d}T12:00:00`).toLocaleDateString('en-US', opts);
  const month: Intl.DateTimeFormatOptions = { month: 'short', day: 'numeric' };
  return `${day(from, month)} – ${day(to, from.slice(0, 7) === to.slice(0, 7) ? { day: 'numeric' } : month)}`;
}

function nearDay(day: string, now: Date): string {
  const days = daysBetween(today(now), day);
  if (days === 0) return 'Today';
  if (days === 1) return 'Tomorrow';
  if (days === -1) return 'Yesterday';
  const d = new Date(+day.slice(0, 4), +day.slice(5, 7) - 1, +day.slice(8, 10));
  const near = Math.abs(days) <= NEAR_DAYS;
  return d.toLocaleDateString('en-US', near ? { month: 'short', day: 'numeric' } : { month: 'short', year: 'numeric' });
}

/** "15:30" as "3:30 PM". */
export function clockLabel(hhmm: string): string {
  const [h, m] = hhmm.split(':').map(Number);
  return new Date(2000, 0, 1, h, m).toLocaleTimeString('en-US', { hour: 'numeric', minute: '2-digit' });
}

/** A day as a note row shows it: "Dec 14" this year, "Dec 14, 2025" before. */
export function dayLabel(ms: number, now = new Date()): string {
  const d = new Date(ms);
  const thisYear = d.getFullYear() === now.getFullYear();
  return d.toLocaleDateString('en-US', thisYear ? { month: 'short', day: 'numeric' } : { month: 'short', day: 'numeric', year: 'numeric' });
}

/** A task's id as the app shows it: the one it had before random ids if it had one, else its own. */
export function taskKey(i: Task): string {
  return i.old_id ?? i.short_id ?? '…';
}

/** "now", "2m", "3h", "4d" since a Unix ms. */
export function ago(ms: number, now = Date.now()): string {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 60) return 'now';
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86_400) return `${Math.floor(s / 3600)}h`;
  return `${Math.floor(s / 86_400)}d`;
}

/** "just now", or "2m ago": `ago` as words that read in a sentence. */
export function sinceText(ms: number, now = Date.now()): string {
  const a = ago(ms, now);
  return a === 'now' ? 'just now' : `${a} ago`;
}

/** Live rows, sorted by position. */
export function visible<T extends { deleted: boolean; position: string }>(rows: Iterable<T>): T[] {
  return [...rows].filter((r) => !r.deleted).sort((a, b) => cmp(a.position, b.position));
}

/** Fields an agent sets this soon after making a task are part of making it. */
const MAKING_MS = 1000;

/** Agents' changes by task id, newest first. A task an agent made says so once, not field by field. */
export function agentMarks(edits: Iterable<AgentEdit>): Map<string, AgentEdit[]> {
  const out = new Map<string, AgentEdit[]>();
  for (const e of edits) {
    if (e.entity !== 'task') continue;
    const list = out.get(e.id) ?? [];
    list.push(e);
    out.set(e.id, list);
  }
  for (const [id, list] of out) {
    const made = list.find((e) => e.created);
    const shown = made ? list.filter((e) => e.created || Math.abs(e.at - made.at) > MAKING_MS) : list;
    out.set(id, shown.sort((a, b) => b.at - a.at));
  }
  return out;
}

/** Live tasks, no notes. */
export function tasksOnly(tasks: Iterable<Task>): Work[] {
  return [...tasks].filter(isWork).filter((t) => !t.deleted);
}

/**
 * Every live note in a space: in one of `topics` (the topics its page
 * lists), or in the space itself. A topic in several spaces brings its
 * notes to each, as it does its tasks.
 */
export function spaceNotesIn(tasks: Iterable<Task>, spaceId: string, topics: readonly Topic[], r: SpaceRows): Task[] {
  const shown = new Set(topics.map((p) => p.id));
  return [...tasks].filter((t) => {
    if (t.deleted || !isNote(t)) return false;
    if (t.topic_id && shown.has(t.topic_id)) return true;
    // Notes in an archived topic went with it.
    const topic = t.topic_id ? r.topics.get(t.topic_id) : undefined;
    if (topic && !topic.deleted && topic.archived_at != null) return false;
    return taskSpaces(t, r).some((a) => a.id === spaceId);
  });
}

/** Most urgent first, then soonest due, then the person's own order, then oldest. */
export function compareTasks(a: Task, b: Task): number {
  return (
    rank(a.priority) - rank(b.priority) ||
    cmp(a.due ?? '9999', b.due ?? '9999') ||
    cmp(a.position, b.position) ||
    a.created - b.created ||
    cmp(a.id, b.id)
  );
}

function rank(p: Priority): number {
  return PRIORITY_ORDER.indexOf(p);
}

export interface Group {
  key: string;
  name: string;
  status?: TaskStatus;
  priority?: Priority;
  /** The notes' own group. */
  note?: true;
  /** The frame its tasks sit in, or null for the ones in none. */
  frame?: string | null;
  /** The topic its tasks are in, or null for the ones in none. */
  topic?: Topic | null;
  tasks: Task[];
}

/**
 * Groups tasks for the list, leaving empty groups out. Notes have a group of
 * their own, by status before the closed ones and by priority last; under a
 * topic or a frame they come after its tasks. By frame, the frames come in
 * their canvas's reading order and the tasks in no frame last; without
 * `frames` (off a topic's page) it groups by status.
 */
export function groupTasks(
  tasks: Task[],
  by: GroupBy,
  frames?: FrameKeys,
  /** A space's topics, in order. One with nothing to do still shows, so it can take a task. */
  topics?: readonly Topic[],
): Group[] {
  const notes = tasks.filter(isNote).sort(byOrder);
  const work = tasks.filter((i) => !isNote(i)).sort(compareTasks);
  const noteGroup: Group[] = notes.length ? [{ key: NOTES, name: 'Notes', note: true, tasks: notes }] : [];
  /** The tasks a test picks, in order, then the notes it does. */
  const picked = (test: (i: Task) => boolean) => [...work, ...notes].filter(test);
  if (by === 'frame' && frames) {
    const known = new Set(frames.frames.map((f) => f.id));
    const frameOf = (t: Task) => {
      const f = frames.of(t);
      return f && known.has(f) ? f : null;
    };
    return [...frames.frames, { id: null, name: 'No frame' }].flatMap((f) => {
      const inGroup = picked((i) => frameOf(i) === f.id);
      // An empty frame still shows, so a row can be dragged into it; No frame shows only with rows.
      if (!inGroup.length && f.id === null) return [];
      const name = f.id === null ? f.name : f.name || 'Untitled frame';
      return [{ key: f.id ?? 'no-frame', name, frame: f.id, tasks: inGroup }];
    });
  }
  if (by === 'topic' && topics) {
    const known = new Set(topics.map((p) => p.id));
    return [...topics, null].flatMap((topic) => {
      const inGroup = picked((i) => (i.topic_id && known.has(i.topic_id) ? i.topic_id : null) === (topic?.id ?? null));
      if (!inGroup.length && (!topic || topic.status === 'done' || topic.status === 'canceled')) return [];
      return [{ key: topic?.id ?? 'no-topic', name: topic?.name ?? 'No topic', topic, tasks: inGroup }];
    });
  }
  if (by === 'priority') {
    const byPriority = PRIORITY_ORDER.map((priority) => ({
      key: String(priority),
      name: PRIORITY_NAMES[priority],
      priority,
      tasks: work.filter((i) => i.priority === priority),
    }));
    return [...byPriority.filter((g) => g.tasks.length), ...noteGroup];
  }
  const byStatus = (statuses: readonly TaskStatus[]) =>
    statuses
      .map((status) => ({ key: status, name: STATUS_NAMES[status], status, tasks: work.filter((i) => i.status === status) }))
      .filter((g) => g.tasks.length);
  return [...byStatus(STATUS_ORDER.filter((s) => !closedStatus(s))), ...noteGroup, ...byStatus(STATUS_ORDER.filter(closedStatus))];
}

/** Notes: in the person's order, then oldest first. */
function byOrder(a: Task, b: Task): number {
  return cmp(a.position, b.position) || a.created - b.created || cmp(a.id, b.id);
}

export interface Progress {
  done: number;
  total: number;
}

/** A topic's tasks done out of all, canceled left out. */
export function topicProgress(p: Topic, tasks: Iterable<Task>): Progress {
  let done = 0;
  let total = 0;
  for (const i of tasks) {
    if (i.deleted || i.topic_id !== p.id || i.status === 'canceled') continue;
    total++;
    if (i.status === 'done') done++;
  }
  return { done, total };
}

/** Whole-number percent done; 0 for an empty topic. */
export function percent(p: Progress): number {
  return p.total ? Math.round((p.done / p.total) * 100) : 0;
}

/** The first line of a markdown description as plain text, for a card. */
export function firstLine(md: string): string {
  const line = md.split('\n').find((l) => l.trim()) ?? '';
  return line
    .replace(/^\s*(#+|[-*+]|\d+\.|>)\s*/, '')
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/[*_`~]/g, '')
    .trim();
}

/** Plain code-point order, the same on every device. */
function cmp(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

const FIELD_NAMES: Record<string, string> = {
  title: 'Title',
  description: 'Description',
  status: 'Status',
  priority: 'Priority',
  labels: 'Labels',
  due: 'Due date',
  do_on: 'Day',
  do_until: 'Last day',
  do_at: 'Time',
  repeats: 'Repeats',
  estimate: 'Estimate',
  space_id: 'Space',
  topic_id: 'Topic',
  parent_id: 'Parent',
  position: 'Order',
  deleted: 'Deleted',
  name: 'Name',
};

/** "Priority raised by claude", "Status changed by n8n", "Made by claude". */
export function describeAgentEdit(e: AgentEdit): string {
  return `${agentEditText(e)} by ${e.agent}`;
}

/** What an agent did, for a line that names the agent beside it: "Priority raised", "Made". */
export function agentEditText(e: AgentEdit): string {
  if (e.created) return 'Made';
  if (e.field === 'priority' && typeof e.prev === 'number' && typeof e.value === 'number') {
    const up = PRIORITY_ORDER.indexOf(e.value as Priority) < PRIORITY_ORDER.indexOf(e.prev as Priority);
    return `Priority ${up ? 'raised' : 'lowered'}`;
  }
  if (e.field === 'deleted' && e.value === true) return 'Deleted';
  if (e.field === 'archived_at') return e.value == null ? 'Unarchived' : 'Archived';
  return `${FIELD_NAMES[e.field] ?? e.field} changed`;
}

export interface Column {
  key: string;
  name: string;
  status?: TaskStatus;
  priority?: Priority;
  /** The notes' own column: a card dropped there loses its status. */
  note?: true;
  tasks: Task[];
}

/** The board's columns, left to right. */
export const BOARD_STATUSES: readonly TaskStatus[] = ['backlog', 'todo', 'in_progress'];
const BOARD_ORDER: readonly TaskStatus[] = [...BOARD_STATUSES, 'done', 'canceled'];

/**
 * Columns for the board, the notes first, then by status or priority: open tasks only (done and canceled stay on the
 * list, unless a status filter picks them), every column shown even when empty so it can take a drop. Cards
 * follow the person's own order, then the list's.
 */
export function boardColumns(tasks: Task[], by: GroupBy, statuses?: readonly string[]): Column[] {
  const open = statuses?.length ? tasks : tasks.filter((i) => !isClosed(i));
  const sort = (xs: Task[]) => xs.sort((a, b) => cmp(a.position, b.position) || compareTasks(a, b));
  // A status filter without "no status" leaves notes out, column and all.
  const notes: Column[] =
    statuses?.length && !statuses.includes(NONE) ? [] : [{ key: NOTES, name: 'Notes', note: true, tasks: sort(open.filter(isNote)) }];
  // The board has no frame columns: by frame, it shows status.
  if (by !== 'priority') {
    const shown = statuses?.length ? BOARD_ORDER.filter((s) => statuses.includes(s)) : BOARD_STATUSES;
    return [...notes, ...shown.map((s) => ({ key: s, name: STATUS_NAMES[s], status: s, tasks: sort(open.filter((i) => i.status === s)) }))];
  }
  return [
    ...notes,
    ...PRIORITY_ORDER.map((p) => ({ key: String(p), name: PRIORITY_NAMES[p], priority: p, tasks: sort(open.filter((i) => !isNote(i) && i.priority === p)) })),
  ];
}
