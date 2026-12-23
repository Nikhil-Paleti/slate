// What slate stores, as the server's sync log describes it. Field names
// match the server's columns so a pulled change maps straight onto a row.

export type Entity =
  | 'space'
  | 'label'
  | 'interest'
  | 'project'
  | 'task'
  | 'habit'
  | 'checkin'
  | 'checkitem'
  | 'timeentry'
  | 'setting'
  | 'link'
  | 'canvas'
  | 'placement'
  | 'frame'
  | 'areaitem';
export const ENTITIES: readonly Entity[] = [
  'space',
  'label',
  'interest',
  'project',
  'task',
  'habit',
  'checkin',
  'checkitem',
  'timeentry',
  'setting',
  'link',
  'canvas',
  'placement',
  'frame',
  'areaitem',
];

export const INTEREST_STATES = ['active', 'someday', 'archived'] as const;
export type InterestState = (typeof INTEREST_STATES)[number];

export const TASK_STATUSES = ['backlog', 'todo', 'in_progress', 'done', 'canceled'] as const;
export type TaskStatus = (typeof TASK_STATUSES)[number];

/** A task is work to do; a note is something to keep on a project or an
 * interest, like a link or an idea, and stays out of task views. */
export const TASK_KINDS = ['task', 'note'] as const;
export type TaskKind = (typeof TASK_KINDS)[number];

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
  /** Minutes he has for the space in a week; null until he sets them. */
  weekly_min: number | null;
  /** Minutes in his working day here, so an estimate can be in days; null until set. */
  day_min: number | null;
}

export interface Label extends Base {
  space_id: string | null;
  name: string;
  color: string;
}

/**
 * Something he keeps getting better at, like Rust or pickleball. It has no
 * space: its projects, tasks and habits carry interest_id and their own space.
 */
export interface Interest extends Base {
  name: string;
  /** One line on why it matters. */
  why: string;
  notes: string;
  state: InterestState;
  /** One of mica's label hues, or '' for none (see color.ts). */
  color: string;
  /** A mica icon name, or '' for a plain dot. */
  icon: string;
  position: string;
  /** Minutes a week for it, per space id, like { "<space id>": 240 }; null for none. */
  budget: Record<string, number> | null;
}

export interface Project extends Base {
  space_id: string | null;
  interest_id: string | null;
  name: string;
  description: string;
  status: ProjectStatus;
  /** One of mica's label hues, or '' to take its main area's (see color.ts). */
  color: string;
  position: string;
  /** When it was archived (Unix ms), or null while live. */
  archived_at: number | null;
  /** When status first became done or canceled, from that change's clock. */
  closed: number | null;
}

export interface Task extends Base {
  space_id: string | null;
  project_id: string | null;
  parent_id: string | null;
  /** Its own interest; a task in a project takes the project's instead. */
  interest_id: string | null;
  title: string;
  description: string;
  status: TaskStatus;
  priority: Priority;
  labels: string[];
  due: string | null;
  position: string;
  /** Set by the server: the 12 in WRK-12. */
  number: number | null;
  /** When status last became done, from that change's clock. */
  completed: number | null;
  /** When status first became done or canceled, from that change's clock. */
  closed: number | null;
  /** When it was archived (Unix ms), or null while live. */
  archived_at: number | null;
  /** How long it should take, in whole minutes; null until it has one. */
  estimate: number | null;
  /** YYYY-MM-DD he means to work on it, apart from its due date. */
  do_on: string | null;
  /** 24-hour HH:MM on its do_on day; ignored without one. */
  do_at: string | null;
  kind: TaskKind;
}

/** Whether a task is a note rather than work to do. */
export function isNote(t: Pick<Task, 'kind'>): boolean {
  return t.kind === 'note';
}

/** Every day, set weekdays (Monday = 1 ... Sunday = 7), or any N days a week. */
export type Schedule = { every: 'day' } | { days: number[] } | { per_week: number };

export interface Habit extends Base {
  space_id: string | null;
  interest_id: string | null;
  name: string;
  notes: string;
  schedule: Schedule;
  /** Times a day that count as done: 1, or 8 for glasses of water. */
  target: number;
  /** YYYY-MM-DD the streak counts from; null for the first check-in. */
  starts: string | null;
  archived: boolean;
  position: string;
  /** One of mica's label hues, or ''. The app shows every habit in its theme (see color.ts). */
  color: string;
  /** A mica icon name like 'book', or '' for a plain dot. */
  icon: string;
  /** How long one session takes, in minutes; null until he sets it. */
  minutes: number | null;
}

/** One habit on one day. Its id is `<habit id>_<yyyymmdd>`. */
export interface Checkin extends Base {
  habit_id: string | null;
  date: string | null;
  count: number;
  /** A day off: it doesn't break the streak. */
  skipped: boolean;
}

/** One line of a task's checklist. */
export interface CheckItem extends Base {
  task_id: string | null;
  text: string;
  done: boolean;
  position: string;
}

/** Time spent on a task. Runs while it has a start and no end. */
export interface TimeEntry extends Base {
  task_id: string | null;
  /** Unix ms. */
  started_at: number | null;
  /** Unix ms; null while the timer runs. */
  ended_at: number | null;
  note: string;
  /** The agent whose tool call made it; null when he did, in the app or the CLI. Only the server writes it. */
  agent: string | null;
}

/**
 * His settings for planning a day: one row, id SETTINGS_ID. Every field
 * is null until he sets it (a switch is off), and the app has no default for any of them.
 */
export interface Setting extends Base {
  /** 24-hour HH:MM from when Today offers to move what's left to tomorrow. */
  evening_at: string | null;
  /** The day his weeks start on, 0 Sunday to 6 Saturday; Monday until set. */
  week_start: number | null;
  /** Archive done or canceled work after this many days closed; never until set. */
  archive_after_days: number | null;
  /** How a task or note opens: over the whole page, or in the bar beside the list; the page until set. */
  open_in: OpenIn | null;
  /** The view a topic opens in until he switches it there; the canvas until set. */
  topic_view: TopicView | null;
  /** The same for an area. */
  area_view: AreaView | null;
  /** The app's one theme color, on every device: one of mica's accents; blue until set. */
  theme_color: string | null;
  /** Whether subtasks show without opening their task first; off until he turns it on. */
  expand_subtasks: boolean;
}

export type OpenIn = 'page' | 'side';
export type TopicView = 'list' | 'board' | 'canvas';
export type AreaView = 'tasks' | 'canvas';

/** How two tasks are linked: the first blocks the second, they relate, or the first led to the second. */
export type LinkKind = 'blocks' | 'relates' | 'source';

/** A link between two tasks (notes too). */
export interface Link extends Base {
  from_id: string | null;
  to_id: string | null;
  kind: LinkKind;
}

/** A project's or an interest's canvas. Its id is `canvas_<that id>`. */
export interface Canvas extends Base {
  project_id: string | null;
  interest_id: string | null;
}

/** Where a task sits on a canvas: rect is "x,y,w,h". */
export interface Placement extends Base {
  canvas_id: string | null;
  task_id: string | null;
  rect: string | null;
}

/** A titled area on a canvas; with a lane it's tied to a task status. */
export interface Frame extends Base {
  canvas_id: string | null;
  name: string;
  /** One of mica's label hues, or '' to let the app choose. */
  color: string;
  rect: string | null;
  lane: TaskStatus | null;
}

/** A further area of a topic (`project_id`), or of a task or note (`task_id`), past the one in its own `interest_id`. */
export interface AreaItem extends Base {
  interest_id: string | null;
  project_id: string | null;
  task_id: string | null;
}

/** The one settings row's id, the same on every device. */
export const SETTINGS_ID = 'me';

export interface Rows {
  space: Space;
  label: Label;
  interest: Interest;
  project: Project;
  task: Task;
  habit: Habit;
  checkin: Checkin;
  checkitem: CheckItem;
  timeentry: TimeEntry;
  setting: Setting;
  link: Link;
  canvas: Canvas;
  placement: Placement;
  frame: Frame;
  areaitem: AreaItem;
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
    space: { ...base, name: '', key: '', position: '', weekly_min: null, day_min: null },
    label: { ...base, space_id: null, name: '', color: '' },
    interest: {
      ...base,
      name: '',
      why: '',
      notes: '',
      state: 'someday',
      color: '',
      icon: '',
      position: '',
      budget: null,
    },
    project: {
      ...base,
      space_id: null,
      interest_id: null,
      name: '',
      description: '',
      status: 'planned',
      color: '',
      position: '',
      archived_at: null,
      closed: null,
    },
    task: {
      ...base,
      space_id: null,
      project_id: null,
      parent_id: null,
      interest_id: null,
      title: '',
      description: '',
      status: 'todo',
      priority: 0,
      labels: [],
      due: null,
      position: '',
      number: null,
      completed: null,
      closed: null,
      archived_at: null,
      estimate: null,
      do_on: null,
      do_at: null,
      kind: 'task',
    },
    habit: {
      ...base,
      space_id: null,
      interest_id: null,
      name: '',
      notes: '',
      schedule: { every: 'day' },
      target: 1,
      starts: null,
      archived: false,
      position: '',
      color: '',
      icon: '',
      minutes: null,
    },
    checkin: { ...base, habit_id: null, date: null, count: 0, skipped: false },
    checkitem: { ...base, task_id: null, text: '', done: false, position: '' },
    timeentry: { ...base, task_id: null, started_at: null, ended_at: null, note: '', agent: null },
    setting: { ...base, evening_at: null, week_start: null, archive_after_days: null, open_in: null, topic_view: null, area_view: null, theme_color: null, expand_subtasks: false },
    link: { ...base, from_id: null, to_id: null, kind: 'relates' },
    canvas: { ...base, project_id: null, interest_id: null },
    placement: { ...base, canvas_id: null, task_id: null, rect: null },
    frame: { ...base, canvas_id: null, name: '', color: '', rect: null, lane: null },
    areaitem: { ...base, interest_id: null, project_id: null, task_id: null },
  };
  return rows[entity] as Rows[E];
}
