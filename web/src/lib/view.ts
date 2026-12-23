// What the screens show, worked out from the replica: which tasks a view
// holds, how they group and sort, and the small labels on each row. Plain
// functions, so they're easy to test and cheap to rerun.

import { inNothing, taskAreas, type AreaRows } from './areas';
import type { AgentEdit } from './persist';
import { isNote, type Task, type TaskStatus, type Priority, type Project, type ProjectStatus, type Space } from './types';

/** A space id, or every space at once. */
export type SpaceChoice = string | 'all';
/** Frame groups a project's list by the frames its cards sit in on its canvas, and topic an area's by its topics. */
export type GroupBy = 'status' | 'priority' | 'frame' | 'topic';

/** A project's canvas frames in reading order, and the frame each task sits in (null for none). */
export interface FrameKeys {
  frames: { id: string; name: string }[];
  of: (task: Task) => string | null;
}
/** Subtasks under their parent (the default), or each on its own like any task. */
export type SubtaskMode = 'nested' | 'separate';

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

export const PROJECT_STATUS_NAMES: Record<ProjectStatus, string> = {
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
  const t = today(now);
  const days = daysBetween(t, i.due);
  const urgent = days <= 0 && !isClosed(i);
  if (days === 0) return { text: 'Today', urgent };
  if (days === 1) return { text: 'Tomorrow', urgent };
  if (days === -1) return { text: 'Yesterday', urgent };
  const d = new Date(+i.due.slice(0, 4), +i.due.slice(5, 7) - 1, +i.due.slice(8, 10));
  const near = Math.abs(days) <= NEAR_DAYS;
  const text = d.toLocaleDateString('en-US', near ? { month: 'short', day: 'numeric' } : { month: 'short', year: 'numeric' });
  return { text, urgent };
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

/** "WRK-41", or "WRK-…" until the server numbers it. */
export function taskKey(i: Task, spaces: ReadonlyMap<string, Space>): string {
  const key = (i.space_id && spaces.get(i.space_id)?.key) || '?';
  return `${key}-${i.number ?? '…'}`;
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

/** Live rows in a space choice, sorted by position. */
export function visible<T extends { deleted: boolean; position: string; space_id?: string | null }>(
  rows: Iterable<T>,
  space: SpaceChoice,
): T[] {
  return [...rows]
    .filter((r) => !r.deleted && (space === 'all' || r.space_id === space))
    .sort((a, b) => cmp(a.position, b.position));
}

export function sortedSpaces(spaces: Iterable<Space>): Space[] {
  return [...spaces].filter((s) => !s.deleted).sort((a, b) => cmp(a.position, b.position) || cmp(a.name, b.name));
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

/** Ids of deleted spaces, whose tasks stay out of the All view. */
export function deletedSpaces(spaces: Iterable<Space>): Set<string> {
  return new Set([...spaces].filter((s) => s.deleted).map((s) => s.id));
}

/** Tasks in a space, live only, no notes, and none from a deleted space. */
export function tasksIn(tasks: Iterable<Task>, space: SpaceChoice, gone: ReadonlySet<string> = new Set()): Task[] {
  return [...tasks].filter(
    (t) => !t.deleted && !isNote(t) && (space === 'all' || t.space_id === space) && !(t.space_id && gone.has(t.space_id)),
  );
}

/** A project's live notes, open then done, each in the person's own order. */
export function notesIn(tasks: Iterable<Task>, projectId: string): { open: Task[]; done: Task[] } {
  return splitNotes(tasks, (t) => t.project_id === projectId);
}

/** One topic's open notes on an area's page; no topic is the ones put right in the area. */
export interface NoteGroup {
  project: Project | null;
  notes: Task[];
}

/**
 * Every note in an area, in the space showing: open ones under each of
 * `projects` (the topics its page lists, in that order) that has any, then
 * the ones in none of those; and the done ones together. A topic in several
 * areas brings its notes to each, as it does its tasks.
 */
export function interestNotesIn(
  tasks: Iterable<Task>,
  interestId: string,
  projects: readonly Project[],
  space: SpaceChoice,
  gone: ReadonlySet<string>,
  r: AreaRows,
): { groups: NoteGroup[]; done: Task[] } {
  const shown = new Set(projects.map((p) => p.id));
  const { open, done } = splitNotes(tasks, (t) => {
    if ((t.space_id && gone.has(t.space_id)) || (space !== 'all' && t.space_id !== space)) return false;
    if (t.project_id && shown.has(t.project_id)) return true;
    // Notes in an archived topic went with it.
    const topic = t.project_id ? r.projects.get(t.project_id) : undefined;
    if (topic && !topic.deleted && topic.archived_at != null) return false;
    return taskAreas(t, r).some((a) => a.id === interestId);
  });
  const groups: NoteGroup[] = projects.map((p) => ({ project: p, notes: open.filter((t) => t.project_id === p.id) }));
  groups.push({ project: null, notes: open.filter((t) => !t.project_id || !shown.has(t.project_id)) });
  return { groups: groups.filter((g) => g.notes.length), done };
}

function splitNotes(tasks: Iterable<Task>, mine: (t: Task) => boolean): { open: Task[]; done: Task[] } {
  const open: Task[] = [];
  const done: Task[] = [];
  for (const t of tasks) {
    if (t.deleted || !isNote(t) || !mine(t)) continue;
    (isClosed(t) ? done : open).push(t);
  }
  const order = (a: Task, b: Task) => cmp(a.position, b.position) || a.created - b.created || cmp(a.id, b.id);
  return { open: open.sort(order), done: done.sort(order) };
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

export interface ListRow {
  /** Its name in the list: the task's id, or for a copy, that and its group. */
  key: string;
  task: Task;
  /**
   * A parent named again over its closed subtasks, in their group and not
   * its own. It's a label: it isn't counted, and pressing it opens the parent.
   */
  copy: boolean;
  /** A subtask shown under its parent. */
  child: boolean;
  /** The key of the row it sits under, for a child. */
  under?: string;
  /** How many subtasks sit under it, folded or not; 0 when none do. */
  kids: number;
  /** A subtask shown away from its parent, so its row names the parent. */
  away: boolean;
}

export interface Group {
  key: string;
  name: string;
  status?: TaskStatus;
  priority?: Priority;
  /** The frame its tasks sit in, or null for the ones in none. */
  frame?: string | null;
  /** The topic its tasks are in, or null for the ones in none. */
  topic?: Project | null;
  rows: ListRow[];
  /** Tasks in the group, not counting subtasks beside their parent, or a parent's copy. */
  count: number;
}

/**
 * Whether a subtask leaves its parent by status: one that's done or canceled
 * goes with the rest that are, though its parent isn't.
 */
function leaves(kid: Task, parent: Task): boolean {
  return isClosed(kid) && kid.status !== parent.status;
}

/**
 * Groups tasks for the list. Nested: a subtask sits under its parent
 * when the parent is in the list too, and never also on its own;
 * otherwise it stands alone, away from its parent. By status, a done or
 * canceled one goes to its own status's group instead, under a copy of its
 * parent. Separate: every task is its own row. Subtasks of a row that isn't
 * open are left out. Empty groups are left out. By frame, the frames come in their
 * canvas's reading order and the tasks in no frame last; without `frames`
 * (off a project's page) it groups by status.
 */
export function groupTasks(
  tasks: Task[],
  by: GroupBy,
  mode: SubtaskMode = 'nested',
  /** Whether a row's subtasks show, by its key. */
  isOpen: (key: string) => boolean = () => true,
  frames?: FrameKeys,
  /** An area's topics, in order. One with nothing to do still shows, so it can take a task. */
  topics?: readonly Project[],
): Group[] {
  const byStatus = by !== 'priority' && !(by === 'frame' && frames) && !(by === 'topic' && topics);
  const byId = new Map(tasks.map((i) => [i.id, i]));
  /** Subtasks by the key of the row they sit under. */
  const children = new Map<string, Task[]>();
  const top: Task[] = [];
  /** By status, the parents named again there. */
  const copies = new Map<TaskStatus, Set<Task>>();
  const copyKey = (task: Task, status: TaskStatus) => `${task.id}:${status}`;
  for (const i of tasks) {
    const parent = mode === 'nested' && i.parent_id ? byId.get(i.parent_id) : undefined;
    if (!parent) {
      top.push(i);
      continue;
    }
    let under = parent.id;
    if (byStatus && leaves(i, parent)) {
      under = copyKey(parent, i.status);
      copies.set(i.status, (copies.get(i.status) ?? new Set()).add(parent));
    }
    children.set(under, [...(children.get(under) ?? []), i]);
  }
  const rowOf = (key: string, task: Task, copy: boolean): ListRow[] => {
    const kids = (children.get(key) ?? []).sort(compareChildren);
    const row = { key, task, copy, child: false, kids: kids.length, away: !copy && task.parent_id !== null };
    if (!isOpen(key)) return [row];
    return [row, ...kids.map((c) => ({ key: c.id, task: c, copy: false, child: true, under: key, kids: 0, away: false }))];
  };
  const rowsOf = (inGroup: Task[]) => inGroup.flatMap((task) => rowOf(task.id, task, false));
  if (by === 'frame' && frames) {
    const known = new Set(frames.frames.map((f) => f.id));
    const frameOf = (t: Task) => {
      const f = frames.of(t);
      return f && known.has(f) ? f : null;
    };
    return [...frames.frames, { id: null, name: 'No frame' }].flatMap((f) => {
      const inGroup = top.filter((i) => frameOf(i) === f.id).sort(compareTasks);
      // An empty frame still shows, so a row can be dragged into it; No frame shows only with rows.
      if (!inGroup.length && f.id === null) return [];
      const name = f.id === null ? f.name : f.name || 'Untitled frame';
      return [{ key: f.id ?? 'no-frame', name, frame: f.id, rows: rowsOf(inGroup), count: inGroup.length }];
    });
  }
  if (by === 'topic' && topics) {
    const known = new Set(topics.map((p) => p.id));
    return [...topics, null].flatMap((topic) => {
      const inGroup = top.filter((i) => (i.project_id && known.has(i.project_id) ? i.project_id : null) === (topic?.id ?? null)).sort(compareTasks);
      if (!inGroup.length && (!topic || topic.status === 'done' || topic.status === 'canceled')) return [];
      return [{ key: topic?.id ?? 'no-topic', name: topic?.name ?? 'No topic', topic, rows: rowsOf(inGroup), count: inGroup.length }];
    });
  }
  if (!byStatus) {
    return PRIORITY_ORDER.flatMap((priority) => {
      const inGroup = top.filter((i) => i.priority === priority).sort(compareTasks);
      if (!inGroup.length) return [];
      return [{ key: String(priority), name: PRIORITY_NAMES[priority], priority, rows: rowsOf(inGroup), count: inGroup.length }];
    });
  }
  return STATUS_ORDER.flatMap((status) => {
    const own = top.filter((i) => i.status === status);
    const named = copies.get(status) ?? new Set();
    const inGroup = [...own, ...named].sort(compareTasks);
    if (!inGroup.length) return [];
    const rows = inGroup.flatMap((task) => (named.has(task) ? rowOf(copyKey(task, status), task, true) : rowOf(task.id, task, false)));
    const moved = [...named].reduce((n, task) => n + children.get(copyKey(task, status))!.length, 0);
    return [{ key: status, name: STATUS_NAMES[status], status, rows, count: own.length + moved }];
  });
}

/** Subtasks read as a checklist: in the person's order, then oldest first. */
function compareChildren(a: Task, b: Task): number {
  return cmp(a.position, b.position) || a.created - b.created || cmp(a.id, b.id);
}

export interface Progress {
  done: number;
  total: number;
}

/** Subtasks done out of all, canceled ones left out. */
export function subProgress(parent: Task, tasks: Iterable<Task>): Progress | null {
  let done = 0;
  let total = 0;
  for (const i of tasks) {
    if (i.deleted || i.parent_id !== parent.id || i.status === 'canceled') continue;
    total++;
    if (i.status === 'done') done++;
  }
  return total ? { done, total } : null;
}

/** A project's tasks done out of all, canceled left out. */
export function projectProgress(p: Project, tasks: Iterable<Task>): Progress {
  let done = 0;
  let total = 0;
  for (const i of tasks) {
    if (i.deleted || i.project_id !== p.id || i.status === 'canceled') continue;
    total++;
    if (i.status === 'done') done++;
  }
  return { done, total };
}

/** Whole-number percent done; 0 for an empty project. */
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
  do_on: 'Do on',
  do_at: 'Time',
  estimate: 'Estimate',
  kind: 'Kind',
  interest_id: 'Area',
  project_id: 'Topic',
  parent_id: 'Parent',
  space_id: 'Space',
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
  tasks: Task[];
}

/** The board's columns, left to right. */
export const BOARD_STATUSES: readonly TaskStatus[] = ['backlog', 'todo', 'in_progress'];
const BOARD_ORDER: readonly TaskStatus[] = [...BOARD_STATUSES, 'done', 'canceled'];

/**
 * Columns for the board, by status or priority: open tasks only (done and canceled stay on the
 * list, unless a status filter picks them), every column shown even when empty so it can take a drop. Cards
 * follow the person's own order, then the list's. Nested: a subtask
 * whose parent has a card rides inside that card, not in a column too,
 * unless it's done or canceled and the board has a column for that.
 */
export function boardColumns(tasks: Task[], by: GroupBy, mode: SubtaskMode = 'nested', statuses?: readonly string[]): Column[] {
  let open = statuses?.length ? tasks : tasks.filter((i) => !isClosed(i));
  if (mode === 'nested') {
    const carded = new Map(open.map((i) => [i.id, i]));
    open = open.filter((i) => {
      const parent = i.parent_id ? carded.get(i.parent_id) : undefined;
      return !parent || (by !== 'priority' && leaves(i, parent));
    });
  }
  const sort = (xs: Task[]) => xs.sort((a, b) => cmp(a.position, b.position) || compareTasks(a, b));
  // The board has no frame columns: by frame, it shows status.
  if (by !== 'priority') {
    const shown = statuses?.length ? BOARD_ORDER.filter((s) => statuses.includes(s)) : BOARD_STATUSES;
    return shown.map((s) => ({
      key: s,
      name: STATUS_NAMES[s],
      status: s,
      tasks: sort(open.filter((i) => i.status === s)),
    }));
  }
  return PRIORITY_ORDER.map((p) => ({
    key: String(p),
    name: PRIORITY_NAMES[p],
    priority: p,
    tasks: sort(open.filter((i) => i.priority === p)),
  }));
}
