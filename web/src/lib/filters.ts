// What a list can be narrowed to: some statuses, priorities, days, due dates,
// labels, and spaces and repeats (on the Inbox) or topics (on a space's page). Values of
// one kind add up, "Urgent or High"; kinds narrow each other, "and due
// today". Plain functions, so every page filters the same way.

import { inNothing, taskSpaces, type SpaceRows } from './space-items';
import { needsPlan, planSpan, type Span } from './plan';
import { isRepeating } from './repeat';
import { isNote, type Label, type Topic, type Task } from './types';
import { NONE, PRIORITY_NAMES, PRIORITY_ORDER, STATUS_NAMES, STATUS_ORDER, daysBetween, isClosed, today } from './view';

export { NONE };

export const FILTER_KINDS = ['status', 'priority', 'day', 'due', 'label', 'space', 'topic', 'repeats'] as const;
export type FilterKind = (typeof FILTER_KINDS)[number];

/** The values picked of each kind. A kind left out, or with none, lets everything through. */
export type Filters = Partial<Record<FilterKind, readonly string[]>>;

/** The day he means to do it, by today; or no plan yet. */
export const DAY_NAMES = { late: 'Late', today: 'Today', week: 'Next 7 days', unplanned: 'Needs a plan' } as const;
export const DUE_NAMES = { late: 'Overdue', today: 'Today', week: 'Next 7 days', none: 'No date' } as const;

/** Every repeat there is, or those of one length. */
export const REPEAT_NAMES = { any: 'All repeating', week: 'Weekly', month: 'Monthly', year: 'Yearly' } as const;

export const FILTER_NAMES: Record<FilterKind, string> = {
  status: 'Status',
  priority: 'Priority',
  day: 'Day',
  due: 'Due',
  label: 'Label',
  space: 'Space',
  topic: 'Topic',
  repeats: 'Repeating',
};

/** Days ahead in "Next 7 days", today included. */
const WEEK_DAYS = 7;

/** What the filters read besides the task. */
export interface FilterRows extends SpaceRows {
  readonly tasks: ReadonlyMap<string, Task>;
  readonly labels: ReadonlyMap<string, Label>;
}

/** What only work to do has. A note has none of them, so one of these filters leaves it out, but for "No status". */
const TASK_KINDS: readonly FilterKind[] = ['status', 'priority', 'day', 'due', 'repeats'];

/** Whether a task has this value of a kind. */
function has(t: Task, kind: FilterKind, value: string, r: FilterRows, now: Date): boolean {
  if (isNote(t) && TASK_KINDS.includes(kind)) return kind === 'status' && value === NONE;
  switch (kind) {
    case 'status':
      return t.status === value;
    case 'priority':
      return String(t.priority) === value;
    case 'day': {
      if (value === 'unplanned') return needsPlan(t);
      const days = planSpan(t);
      return days !== null && within(days, value, t, now);
    }
    case 'due': {
      if (value === NONE || t.due === null) return value === NONE && t.due === null;
      return within({ from: t.due, to: t.due }, value, t, now);
    }
    case 'label':
      return value === NONE ? !t.labels.some((id) => isLive(r.labels.get(id))) : t.labels.includes(value);
    case 'space':
      return value === NONE ? inNothing(t, r) : taskSpaces(t, r).some((a) => a.id === value);
    case 'topic':
      return value === NONE ? !isLive(topicOf(t, r)) : t.topic_id === value;
    case 'repeats':
      return isRepeating(t) && (value === 'any' || t.repeats.every === value);
  }
}

/** Whether any of a task's days is today or in the next ones, or all are past. What's done isn't late. */
function within({ from, to }: Span, value: string, t: Task, now: Date): boolean {
  const [first, last] = [daysBetween(today(now), from), daysBetween(today(now), to)];
  if (value === 'late') return last < 0 && !isClosed(t);
  return last >= 0 && first <= (value === 'today' ? 0 : WEEK_DAYS);
}

const isLive = (row: { deleted: boolean } | undefined): boolean => row?.deleted === false;
const topicOf = (t: Task, r: FilterRows): Topic | undefined => (t.topic_id ? r.topics.get(t.topic_id) : undefined);

/** Whether a task passes every filter, `except` one kind's. */
export function fits(t: Task, filters: Filters, r: FilterRows, now: Date, except?: FilterKind): boolean {
  return FILTER_KINDS.every((kind) => {
    const picked = filters[kind];
    return kind === except || !picked?.length || picked.some((value) => has(t, kind, value, r, now));
  });
}

/** Whether any of these kinds has something picked. */
export function filtering(filters: Filters, kinds: readonly FilterKind[] = FILTER_KINDS): boolean {
  return kinds.some((kind) => !!filters[kind]?.length);
}

/** The filters with one value put in or taken out. */
export function toggled(filters: Filters, kind: FilterKind, value: string): Filters {
  const picked = filters[kind] ?? [];
  return withPicked(filters, kind, picked.includes(value) ? picked.filter((v) => v !== value) : [...picked, value]);
}

/** The filters with exactly these values of a kind; with none, the kind goes. */
export function withPicked(filters: Filters, kind: FilterKind, picked: readonly string[]): Filters {
  const { [kind]: _, ...rest } = filters;
  return picked.length ? { ...rest, [kind]: picked } : rest;
}

/** One value a kind offers. */
export interface FilterOption {
  value: string;
  name: string;
  /** Tasks that would show with it picked, beside what the other kinds let through. */
  count: number;
  picked: boolean;
}

/**
 * What a kind offers over these tasks. Statuses, priorities and dates are
 * always all there, so they keep their places. Labels, spaces and topics are
 * the ones in use here, and any picked one, so it can be taken out. Repeats
 * are there once something here does.
 */
export function filterOptions(kind: FilterKind, tasks: readonly Task[], filters: Filters, r: FilterRows, now: Date): FilterOption[] {
  const picked = filters[kind] ?? [];
  const rest = tasks.filter((t) => fits(t, filters, r, now, kind));
  const option = (value: string, name: string): FilterOption => ({
    value,
    name,
    count: rest.filter((t) => has(t, kind, value, r, now)).length,
    picked: picked.includes(value),
  });
  const named = (rows: ReadonlyMap<string, { id: string; name: string; deleted: boolean }>, used: Iterable<string>, none: string) => {
    const live = [...new Set([...used, ...picked])].map((id) => rows.get(id)).filter((row) => row?.deleted === false);
    if (!live.length) return [];
    const options = live.map((row) => option(row!.id, row!.name)).sort((a, b) => a.name.localeCompare(b.name));
    return [...options, option(NONE, none)];
  };
  switch (kind) {
    case 'status':
      return [...STATUS_ORDER.map((s) => option(s, STATUS_NAMES[s])), option(NONE, 'No status')];
    case 'priority':
      return PRIORITY_ORDER.map((p) => option(String(p), PRIORITY_NAMES[p]));
    case 'day':
      return Object.entries(DAY_NAMES).map(([value, name]) => option(value, name));
    case 'due':
      return Object.entries(DUE_NAMES).map(([value, name]) => option(value, name));
    case 'label':
      return named(r.labels, tasks.flatMap((t) => t.labels), 'No label');
    case 'space':
      return named(r.spaces, tasks.flatMap((t) => taskSpaces(t, r).filter((a) => a.state !== 'archived').map((a) => a.id)), 'No space');
    case 'topic':
      return named(r.topics, tasks.flatMap((t) => t.topic_id ?? []), 'No topic');
    case 'repeats':
      return picked.length || tasks.some(isRepeating) ? Object.entries(REPEAT_NAMES).map(([value, name]) => option(value, name)) : [];
  }
}

/** Saved filters, less anything this app doesn't know. */
export function knownFilters(saved: unknown): Filters {
  if (typeof saved !== 'object' || saved === null) return {};
  let out: Filters = {};
  for (const kind of FILTER_KINDS) {
    const picked = (saved as Record<string, unknown>)[kind];
    if (Array.isArray(picked)) out = withPicked(out, kind, picked.filter((v): v is string => typeof v === 'string'));
  }
  return out;
}
