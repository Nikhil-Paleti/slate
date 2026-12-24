// What slate stores, as the server's sync log describes it. Field names
// match the server's columns so a pulled change maps straight onto a row.

import type { Repeats } from './repeat';

export type Entity =
  | 'label'
  | 'space'
  | 'topic'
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
  | 'spaceitem'
  | 'file';
export const ENTITIES: readonly Entity[] = [
  'label',
  'space',
  'topic',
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
  'spaceitem',
  'file',
];

export const SPACE_STATES = ['active', 'someday', 'archived'] as const;
export type SpaceState = (typeof SPACE_STATES)[number];

export const TASK_STATUSES = ['backlog', 'todo', 'in_progress', 'done', 'canceled'] as const;
export type TaskStatus = (typeof TASK_STATUSES)[number];

export const TOPIC_STATUSES = ['planned', 'active', 'paused', 'done', 'canceled'] as const;
export type TopicStatus = (typeof TOPIC_STATUSES)[number];

/** 0 none, 1 urgent, 2 high, 3 medium, 4 low. */
export type Priority = 0 | 1 | 2 | 3 | 4;

interface Base {
  id: string;
  deleted: boolean;
  /** Unix ms of the row's oldest and newest field change. */
  created: number;
  updated: number;
}

export interface Label extends Base {
  name: string;
  color: string;
}

/**
 * Something he keeps getting better at, like Rust or pickleball. Its
 * topics, tasks and habits carry space_id.
 */
export interface Space extends Base {
  name: string;
  /** One line on why it matters. */
  why: string;
  notes: string;
  state: SpaceState;
  /** One of mica's label hues, or '' for none (see color.ts). */
  color: string;
  /** A mica icon name, or '' for a plain dot. */
  icon: string;
  position: string;
  /** What deleting it changed, to put back; null while it's live. */
  removed: Kept[] | null;
}

/** One field a space's delete changed: the row, the field, its value before and after. */
export type Kept = [entity: Entity, id: string, field: string, was: string | boolean | null, now: string | boolean | null];

export interface Topic extends Base {
  space_id: string | null;
  name: string;
  description: string;
  status: TopicStatus;
  /** One of mica's label hues, or '' to take its main space's (see color.ts). */
  color: string;
  position: string;
  /** When it was archived (Unix ms), or null while live. */
  archived_at: number | null;
  /** When status first became done or canceled, from that change's clock. */
  closed: number | null;
}

export interface Task extends Base {
  topic_id: string | null;
  parent_id: string | null;
  /** Its own space; a task in a topic takes the topic's instead. */
  space_id: string | null;
  title: string;
  description: string;
  /** Null for a note: something to keep, like a link or an idea, rather than work to do. */
  status: TaskStatus | null;
  priority: Priority;
  labels: string[];
  due: string | null;
  position: string;
  /** Its place on the Notes page, apart from `position`: '' until moved there. */
  notes_position: string;
  /** Its id for people and agents: 8 random characters, made with it (see short-id.ts). Set once. */
  short_id: string | null;
  /** The id it had before random ones, like PER-12, which still finds it. Only the server writes it. */
  old_id: string | null;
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
  /** The last day, for a task that takes several from do_on; means nothing unless it's after that. */
  do_until: string | null;
  /** 24-hour HH:MM on its do_on day; ignored without one. */
  do_at: string | null;
  /** How it comes back once it's done; null for a task that doesn't. */
  repeats: Repeats | null;
  /** YYYY-MM-DD this turn of a repeat stands for, wherever its day was moved. */
  repeat_day: string | null;
  /** The turn this one took the place of, when that was missed. */
  missed_on: string | null;
}

/** A task that is work to do. */
export type Work = Task & { status: TaskStatus };

/** Whether a task is work to do rather than a note. */
export function isWork(t: Task): t is Work {
  return t.status !== null;
}

/** Whether a task is a note: it has no status. */
export function isNote(t: Pick<Task, 'status'>): boolean {
  return t.status === null;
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
  /** One of mica's label hues, or ''. The app shows every habit in its theme (see color.ts). */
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

/** One line of a task's checklist. */
export interface CheckItem extends Base {
  task_id: string | null;
  text: string;
  done: boolean;
  position: string;
}

/** Time spent on a task, from its start to its end. */
export interface TimeEntry extends Base {
  task_id: string | null;
  /** Unix ms. */
  started_at: number | null;
  /** Unix ms. Never null on the server; null here until it arrives. */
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
  /** The same for a space. */
  space_view: SpaceView | null;
  /** The app's one theme color, on every device: one of mica's accents; blue until set. */
  theme_color: string | null;
  /** The largest picture he lets in, in MB; no limit until set. */
  file_max_mb: number | null;
  /** Remove pictures nothing has shown for this many days; never until set. */
  remove_files_after_days: number | null;
}

export type OpenIn = 'page' | 'side';
export type TopicView = 'list' | 'board' | 'canvas';
export type SpaceView = 'tasks' | 'canvas';

/** How two tasks are linked: the first blocks the second, they relate, or the first led to the second. */
/** `source` is from before, and reads as related. */
export type LinkKind = 'blocks' | 'relates' | 'source';

/** A link between two tasks (notes too). */
export interface Link extends Base {
  from_id: string | null;
  to_id: string | null;
  kind: LinkKind;
}

/** A topic's or a space's canvas. Its id is `canvas_<that id>`. */
export interface Canvas extends Base {
  topic_id: string | null;
  space_id: string | null;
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

/** A further space of a topic (`topic_id`), or of a task or note (`task_id`), past the one in its own `space_id`. */
export interface SpaceItem extends Base {
  space_id: string | null;
  topic_id: string | null;
  task_id: string | null;
}

/** What slate keeps of a picture beside its bytes. Only the server writes these. */
export interface FileInfo extends Base {
  name: string;
  mime: string;
  /** In bytes. */
  size: number;
  /** In pixels. */
  width: number;
  height: number;
}

/** The one settings row's id, the same on every device. */
export const SETTINGS_ID = 'me';

export interface Rows {
  label: Label;
  space: Space;
  topic: Topic;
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
  spaceitem: SpaceItem;
  file: FileInfo;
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
    label: { ...base, name: '', color: '' },
    space: {
      ...base,
      name: '',
      why: '',
      notes: '',
      state: 'someday',
      color: '',
      icon: '',
      position: '',
      removed: null,
    },
    topic: {
      ...base,
      space_id: null,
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
      topic_id: null,
      parent_id: null,
      space_id: null,
      title: '',
      description: '',
      status: null,
      priority: 0,
      labels: [],
      due: null,
      position: '',
      notes_position: '',
      short_id: null,
      old_id: null,
      completed: null,
      closed: null,
      archived_at: null,
      estimate: null,
      do_on: null,
      do_until: null,
      do_at: null,
      repeats: null,
      repeat_day: null,
      missed_on: null,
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
    checkitem: { ...base, task_id: null, text: '', done: false, position: '' },
    timeentry: { ...base, task_id: null, started_at: null, ended_at: null, note: '', agent: null },
    setting: { ...base, evening_at: null, week_start: null, archive_after_days: null, open_in: null, topic_view: null, space_view: null, theme_color: null, file_max_mb: null, remove_files_after_days: null },
    link: { ...base, from_id: null, to_id: null, kind: 'relates' },
    canvas: { ...base, topic_id: null, space_id: null },
    placement: { ...base, canvas_id: null, task_id: null, rect: null },
    frame: { ...base, canvas_id: null, name: '', color: '', rect: null, lane: null },
    spaceitem: { ...base, space_id: null, topic_id: null, task_id: null },
    file: { ...base, name: '', mime: '', size: 0, width: 0, height: 0 },
  };
  return rows[entity] as Rows[E];
}
