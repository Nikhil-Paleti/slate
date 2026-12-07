// What slate stores, as the server's sync log describes it. Field names
// match the server's columns so a pulled change maps straight onto a row.

export type Entity = 'space' | 'label' | 'project' | 'issue' | 'habit' | 'checkin' | 'checkitem' | 'timeentry';
export const ENTITIES: readonly Entity[] = [
  'space',
  'label',
  'project',
  'issue',
  'habit',
  'checkin',
  'checkitem',
  'timeentry',
];

export const ISSUE_STATUSES = ['backlog', 'todo', 'in_progress', 'done', 'canceled'] as const;
export type IssueStatus = (typeof ISSUE_STATUSES)[number];

export const PROJECT_STATUSES = ['planned', 'active', 'paused', 'done', 'canceled'] as const;
export type ProjectStatus = (typeof PROJECT_STATUSES)[number];

/** 0 none, 1 urgent, 2 high, 3 medium, 4 low. */
export type Priority = 0 | 1 | 2 | 3 | 4;

interface Base {
  id: string;
  deleted: boolean;
  /** Unix ms of the row's oldest and newest field change. */
  created: number;
  updated: number;
}

export interface Space extends Base {
  name: string;
  key: string;
  position: string;
}

export interface Label extends Base {
  space_id: string | null;
  name: string;
  color: string;
}

export interface Project extends Base {
  space_id: string | null;
  name: string;
  description: string;
  status: ProjectStatus;
  position: string;
}

export interface Issue extends Base {
  space_id: string | null;
  project_id: string | null;
  parent_id: string | null;
  title: string;
  description: string;
  status: IssueStatus;
  priority: Priority;
  labels: string[];
  due: string | null;
  position: string;
  /** Set by the server: the 12 in WRK-12. */
  number: number | null;
  /** When status last became done, from that change's clock. */
  completed: number | null;
}

/** Every day, set weekdays (Monday = 1 ... Sunday = 7), or any N days a week. */
export type Schedule = { every: 'day' } | { days: number[] } | { per_week: number };

export interface Habit extends Base {
  space_id: string | null;
  name: string;
  notes: string;
  schedule: Schedule;
  /** Times a day that count as done: 1, or 8 for glasses of water. */
  target: number;
  /** YYYY-MM-DD the streak counts from; null for the first check-in. */
  starts: string | null;
  archived: boolean;
  position: string;
  /** One of mica's label hues, or '' to let the app pick (see habitHue). */
  color: string;
  /** A mica icon name like 'book', or '' for a plain dot. */
  icon: string;
}

/** One habit on one day. Its id is `<habit id>_<yyyymmdd>`. */
export interface Checkin extends Base {
  habit_id: string | null;
  date: string | null;
  count: number;
  /** A day off: it doesn't break the streak. */
  skipped: boolean;
}

/** One line of an issue's checklist. */
export interface CheckItem extends Base {
  issue_id: string | null;
  text: string;
  done: boolean;
  position: string;
}

/** Time spent on an issue. Runs while it has a start and no end. */
export interface TimeEntry extends Base {
  issue_id: string | null;
  /** Unix ms. */
  started_at: number | null;
  /** Unix ms; null while the timer runs. */
  ended_at: number | null;
  note: string;
}

export interface Rows {
  space: Space;
  label: Label;
  project: Project;
  issue: Issue;
  habit: Habit;
  checkin: Checkin;
  checkitem: CheckItem;
  timeentry: TimeEntry;
}

export type Row = Rows[Entity];

/** One field of one row, as devices push it. */
export interface Change {
  entity: Entity;
  id: string;
  field: string;
  value: unknown;
  hlc: string;
}

/** A change as the server logged it. */
export interface LoggedChange extends Change {
  seq: number;
  author: string;
  /** The token or app used; absent when the person signed in themselves. */
  agent?: string;
}

/** What a fresh row of each kind looks like, matching the server's defaults. */
export function blank<E extends Entity>(entity: E, id: string): Rows[E] {
  const base = { id, deleted: false, created: 0, updated: 0 };
  const rows: Rows = {
    space: { ...base, name: '', key: '', position: '' },
    label: { ...base, space_id: null, name: '', color: '' },
    project: { ...base, space_id: null, name: '', description: '', status: 'planned', position: '' },
    issue: {
      ...base,
      space_id: null,
      project_id: null,
      parent_id: null,
      title: '',
      description: '',
      status: 'todo',
      priority: 0,
      labels: [],
      due: null,
      position: '',
      number: null,
      completed: null,
    },
    habit: {
      ...base,
      space_id: null,
      name: '',
      notes: '',
      schedule: { every: 'day' },
      target: 1,
      starts: null,
      archived: false,
      position: '',
      color: '',
      icon: '',
    },
    checkin: { ...base, habit_id: null, date: null, count: 0, skipped: false },
    checkitem: { ...base, issue_id: null, text: '', done: false, position: '' },
    timeentry: { ...base, issue_id: null, started_at: null, ended_at: null, note: '' },
  };
  return rows[entity] as Rows[E];
}
