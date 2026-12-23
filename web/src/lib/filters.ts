// What a list can be narrowed to: some statuses, priorities, due dates,
// labels, and areas (on the Inbox) or topics (on an area's page). Values of
// one kind add up, "Urgent or High"; kinds narrow each other, "and due
// today". Plain functions, so every page filters the same way.

import { inNothing, taskAreas, type AreaRows } from './areas';
import { isNote, type Label, type Project, type Task } from './types';
import { PRIORITY_NAMES, PRIORITY_ORDER, STATUS_NAMES, STATUS_ORDER, daysBetween, isClosed, today } from './view';

export const FILTER_KINDS = ['status', 'priority', 'due', 'label', 'area', 'topic'] as const;
export type FilterKind = (typeof FILTER_KINDS)[number];

/** The values picked of each kind. A kind left out, or with none, lets everything through. */
export type Filters = Partial<Record<FilterKind, readonly string[]>>;

/** The value for work with none of a kind: no label, no area, no topic, no date. */
export const NONE = 'none';

export const DUE_NAMES = { late: 'Overdue', today: 'Today', week: 'Next 7 days', none: 'No date' } as const;

export const FILTER_NAMES: Record<FilterKind, string> = {
  status: 'Status',
  priority: 'Priority',
  due: 'Due',
  label: 'Label',
  area: 'Area',
  topic: 'Topic',
};

/** Days ahead in "Next 7 days", today included. */
const WEEK_DAYS = 7;

/** What the filters read besides the task. */
export interface FilterRows extends AreaRows {
  readonly tasks: ReadonlyMap<string, Task>;
  readonly labels: ReadonlyMap<string, Label>;
}

/** What only work to do has. A note has none of them, so one of these filters leaves it out. */
const TASK_KINDS: readonly FilterKind[] = ['status', 'priority', 'due'];

/** Whether a task has this value of a kind. */
function has(t: Task, kind: FilterKind, value: string, r: FilterRows, now: Date): boolean {
  if (isNote(t) && TASK_KINDS.includes(kind)) return false;
  switch (kind) {
    case 'status':
      return t.status === value;
    case 'priority':
      return String(t.priority) === value;
    case 'due': {
      if (value === NONE || t.due === null) return value === NONE && t.due === null;
      const days = daysBetween(today(now), t.due);
      if (value === 'late') return days < 0 && !isClosed(t);
      return value === 'today' ? days === 0 : days >= 0 && days <= WEEK_DAYS;
    }
    case 'label':
      return value === NONE ? !t.labels.some((id) => isLive(r.labels.get(id))) : t.labels.includes(value);
    case 'area':
      return value === NONE ? unfiled(t, r) : taskAreas(t, r).some((a) => a.id === value);
    case 'topic':
      return value === NONE ? !isLive(topicOf(t, r)) : t.project_id === value;
  }
}

const isLive = (row: { deleted: boolean } | undefined): boolean => row?.deleted === false;
const topicOf = (t: Task, r: FilterRows): Project | undefined => (t.project_id ? r.projects.get(t.project_id) : undefined);

/** In no topic and no area. A subtask is filed where its parent is. */
function unfiled(t: Task, r: FilterRows): boolean {
  const parent = t.parent_id ? r.tasks.get(t.parent_id) : undefined;
  return inNothing(t, r) && !(isLive(parent) && !inNothing(parent!, r));
}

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
 * always all there, so they keep their places. Labels, areas and topics are
 * the ones in use here, and any picked one, so it can be taken out.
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
      return STATUS_ORDER.map((s) => option(s, STATUS_NAMES[s]));
    case 'priority':
      return PRIORITY_ORDER.map((p) => option(String(p), PRIORITY_NAMES[p]));
    case 'due':
      return Object.entries(DUE_NAMES).map(([value, name]) => option(value, name));
    case 'label':
      return named(r.labels, tasks.flatMap((t) => t.labels), 'No label');
    case 'area':
      return named(r.interests, tasks.flatMap((t) => taskAreas(t, r).filter((a) => a.state !== 'archived').map((a) => a.id)), 'No area');
    case 'topic':
      return named(r.projects, tasks.flatMap((t) => t.project_id ?? []), 'No topic');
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
