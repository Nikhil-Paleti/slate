// The live figures the screens draw from: the session's data, filtered and
// grouped by what the Ui says is showing. Everything here is $derived, so
// it reruns only when the rows or the choices it reads change.

import { iconPath, type Accent, type IconName } from 'mica';
import { SvelteMap } from 'svelte/reactivity';
import { ownArchived, topicArchived, taskArchived } from './archive';
import { topicClosed, topicClosedAt } from './closing';
import { taskSpaces, topicSpaces } from './space-items';
import { canvasId, cardsOn, frameOf, framesOn } from './canvas';
import { checklistCounts, itemsOf } from './checklist';
import { themeOf, topicTheme } from './color';
import { filterOptions, filtering, fits, type FilterKind, type FilterOption, type Filters } from './filters';
import { activeHabits, habitDay, habitStats, type Stats } from './habits';
import { spaceFacts, sortedSpaces, type Facts } from './spaces';
import { moveSelection } from './keys';
import type { AgentEdit } from './persist';
import type { Session } from './session.svelte';
import { weekStartOf, spaceViewOf, expandSubtasksOf, topicViewOf } from './settings';
import { needsPlan } from './plan';
import { readShortId } from './short-id';
import { dayPlan, plannedMinutes, type Section } from './today';
import { entriesOf, taskTimes, topicTimes, runningEntries, type TaskTime } from './time';
import { isNote, type CheckItem, type Habit, type Space, type Task, type Label, type Topic, type TimeEntry } from './types';
import { unsorted } from './topics';
import type { Ui, View } from './ui.svelte';
import {
  agentMarks,
  boardColumns,
  groupTasks,
  isClosed,
  tasksOnly,
  spaceNotesIn,
  notesIn,
  taskKey,
  topicProgress,
  subProgress,
  today,
  visible,
  type Column,
  type FrameKeys,
  type Group,
  type ListRow,
  type NoteGroup,
  type GroupBy,
  type Progress,
} from './view';

/** Where a task sits: a topic, or a space right in. */
export interface Home {
  name: string;
  icon: IconName | (string & {});
  topic: boolean;
}

export class Screen {
  readonly session: Session;
  readonly ui: Ui;

  /** Ticks every minute so "Today" and "2m ago" stay right. */
  now = $state(new Date());

  readonly marks = $derived.by<Map<string, AgentEdit[]>>(() =>
    agentMarks(this.session.replica.agentEdits.values()),
  );

  /** Live topics; archived ones stay out. */
  readonly topics = $derived.by<Topic[]>(() =>
    visible(this.session.replica.topics.values()).filter((p) => !topicArchived(p, this.session.replica)),
  );

  /** Closed topics: archived, done or canceled, or closed with their spaces. */
  readonly closedTopics = $derived.by<Topic[]>(() =>
    visible(this.session.replica.topics.values()).filter((p) => topicClosed(p, this.session.replica)),
  );

  /** The open topic's tasks and notes archived on their own (or with their parent). */
  readonly topicArchived = $derived.by<Task[]>(() => {
    const p = this.topic;
    if (!p) return [];
    const r = this.session.replica;
    return [...r.tasks.values()].filter((t) => !t.deleted && t.topic_id === p.id && ownArchived(t, r));
  });

  /** A space's closed topics, and archived work homed on it. */
  archivedOfSpace(id: string): { topics: Topic[]; tasks: Task[] } {
    const r = this.session.replica;
    const topics = [...r.topics.values()].filter(
      (p) => !p.deleted && topicClosedAt(p) !== null && topicSpaces(p, r).some((a) => a.id === id),
    );
    const tasks = [...r.tasks.values()].filter((t) => {
      if (t.deleted || !ownArchived(t, r)) return false;
      const topic = t.topic_id ? r.topics.get(t.topic_id) : undefined;
      // Work in an archived topic goes with the topic's row.
      if (topic && !topic.deleted && topic.archived_at != null) return false;
      return taskSpaces(t, r).some((a) => a.id === id);
    });
    return { topics, tasks };
  }

  readonly topic = $derived.by(() =>
    this.ui.topic ? (this.session.replica.topics.get(this.ui.topic) ?? null) : null,
  );

  /** The space whose own page shows. */
  readonly space = $derived.by<Space | null>(() => {
    const space = this.ui.page === 'space' && this.ui.space ? this.session.replica.spaces.get(this.ui.space) : undefined;
    return space && !space.deleted ? space : null;
  });

  /**
   * The theme of the space or topic whose page is open; a task opened from
   * that page stays in it. Undefined on every other page, and for one with
   * no color.
   */
  readonly openTheme = $derived.by<Accent | undefined>(() => {
    const { ui } = this;
    const r = this.session.replica;
    if (ui.at === 'tasks') return this.topic && !this.topic.deleted ? topicTheme(this.topic, r) : undefined;
    const space = ui.at === 'space' && ui.space ? r.spaces.get(ui.space) : undefined;
    return space && !space.deleted ? themeOf(space.color) : undefined;
  });

  /** Every task, archived ones too. */
  readonly allTasks = $derived.by<Task[]>(() => tasksOnly(this.session.replica.tasks.values()));

  /** Every note, archived ones too. */
  private readonly allNotes = $derived.by<Task[]>(() => [...this.session.replica.tasks.values()].filter((t) => !t.deleted && isNote(t)));

  /** Live tasks: archived work stays out of everyday views. */
  readonly liveTasks = $derived.by<Task[]>(() =>
    this.allTasks.filter((t) => !taskArchived(t, this.session.replica)),
  );

  /** Today's plan: what's late, what's planned, what's due with no day, what's under way and what's next. */
  readonly todayPlan = $derived.by<Section[]>(() => dayPlan(this.liveTasks, today(this.now), this.now));

  /** The minutes today adds up to, what's late included. */
  readonly todayMinutes = $derived.by<number>(() => plannedMinutes(this.todayPlan));

  /** Open tasks with no estimate or no day. */
  readonly unplanned = $derived.by<Task[]>(() => this.liveTasks.filter(needsPlan));

  /** The page the filters are on: a topic's or a space's id, or the Inbox. */
  private readonly filterPage = $derived.by(() =>
    this.ui.topic ?? (this.ui.page === 'space' && this.ui.space ? this.ui.space : 'inbox'),
  );

  /** What the page showing is narrowed to. */
  readonly filters = $derived.by<Filters>(() => this.ui.filtersOn(this.filterPage));

  /** Narrows the page showing. A row that goes with it isn't selected any more, so no key acts on it unseen. */
  filter(filters: Filters): void {
    this.ui.setFilters(this.filterPage, filters);
    const on = (tasks: readonly Task[]) => tasks.some((t) => t.id === this.ui.selected);
    if (on(this.pool) && !on(this.tasks)) this.ui.selected = null;
  }

  /**
   * The filters the page offers in a view. Notes have only labels. A topic's page is one
   * topic, in the same spaces throughout, and a space's canvas has only its own work.
   */
  filterKinds(view: View): FilterKind[] {
    if (view === 'notes') return ['label'];
    const kinds: FilterKind[] = ['status', 'priority', 'day', 'due', 'label'];
    if (this.topic || view === 'canvas') return kinds;
    return [...kinds, this.space ? 'topic' : 'space'];
  }

  /** What a filter offers in a view of the page showing, with how much each value would show. */
  filterOptions(kind: FilterKind, view: View = 'list'): FilterOption[] {
    // The statuses count closed work too, since picking one brings it in.
    const from = view === 'notes' ? this.pageNotes : view === 'canvas' ? this.carded : kind === 'status' ? this.pool : this.inSight;
    const filters = view === 'notes' ? this.noteFilters : this.filters;
    return filterOptions(kind, from, filters, this.session.replica, this.now);
  }

  /** What's on the page's canvas. */
  private readonly carded = $derived.by<Task[]>(() => {
    const home = this.topic ?? this.space;
    return home ? cardsOn(this.session.replica, canvasId(home.id)).map((c) => c.task) : [];
  });

  /** Whether the page showing would list this, but for its filters. A canvas only fades what doesn't fit. */
  hides(id: string): boolean {
    if ((this.ui.page !== 'tasks' && !this.space) || this.ui.view === 'canvas') return false;
    const has = (rows: readonly Task[]) => rows.some((t) => t.id === id);
    if (this.ui.view !== 'notes') return has(this.pool) && !has(this.tasks);
    return has(this.pageNotes) && !has(this.noted(this.pageNotes));
  }

  /** The page's filters, less any a view doesn't offer. */
  private filtersIn(view: View): Filters {
    return Object.fromEntries(this.filterKinds(view).map((kind) => [kind, this.filters[kind] ?? []]));
  }

  /** On a canvas nothing goes or moves for a filter: the cards that don't fit fade. */
  readonly fadedCards = $derived.by<ReadonlySet<string> | null>(() => {
    const filters = this.filtersIn('canvas');
    if (!filtering(filters)) return null;
    return new Set(this.carded.filter((t) => !fits(t, filters, this.session.replica, this.now)).map((t) => t.id));
  });

  private readonly noteFilters = $derived.by<Filters>(() => this.filtersIn('notes'));
  private noted(notes: Task[]): Task[] {
    return notes.filter((t) => fits(t, this.noteFilters, this.session.replica, this.now));
  }

  /** The tasks and notes the page showing holds, before its filters. */
  readonly pool = $derived.by<Task[]>(() => {
    const p = this.topic;
    // A topic's own page shows its work even while the topic is archived.
    if (p) return [...this.allTasks, ...this.allNotes].filter((i) => i.topic_id === p.id && !ownArchived(i, this.session.replica));
    if (this.space) return [...(this.spaceFacts.get(this.space.id)?.tasks ?? []), ...this.allSpaceNotes.flatMap((g) => g.notes)];
    return [...this.liveTasks, ...this.allNotes.filter((t) => !taskArchived(t, this.session.replica))];
  });

  /** A space's page leaves its closed work out, under its topics, until a status filter is on. */
  private readonly inSight = $derived.by<Task[]>(() =>
    this.space && !filtering(this.filters, ['status']) ? this.pool.filter((t) => !isClosed(t)) : this.pool,
  );

  readonly tasks = $derived.by<Task[]>(() =>
    filtering(this.filters) ? this.inSight.filter((t) => fits(t, this.filters, this.session.replica, this.now)) : this.inSight,
  );

  /**
   * Why the list is empty, when it is: still loading, nothing added yet,
   * nothing the filters let through though there's work, or all of that done.
   */
  readonly empty = $derived.by<'reload' | 'loading' | 'none' | 'filtered' | 'done' | null>(() => {
    if (this.tasks.length) return null;
    if (!this.session.loaded) return this.session.reload ? 'reload' : 'loading';
    if (!this.pool.length) return 'none';
    return this.pool.every(isClosed) ? 'done' : 'filtered';
  });

  /** The list's rows he opened (true) or folded (false), by key. Not saved: the rest go by his setting. */
  private readonly opened = new SvelteMap<string, boolean>();
  /** Whether subtasks show until he folds them, from his settings. */
  readonly expandSubtasks = $derived.by<boolean>(() => expandSubtasksOf(this.session.replica));
  /** Whether a row's subtasks show under it. */
  readonly isOpen = (key: string): boolean => this.opened.get(key) ?? this.expandSubtasks;

  /** What the page's rows group by: by frame only on a topic's list, else by status in its place. A space has its own. */
  readonly groupBy = $derived.by<GroupBy>(() => {
    if (this.space) return this.ui.spaceGroupBy === 'topic' && this.ui.view === 'board' ? 'status' : this.ui.spaceGroupBy;
    return this.ui.groupBy === 'frame' && !(this.topic && this.ui.layout !== 'board') ? 'status' : this.ui.groupBy;
  });

  group(by: GroupBy): void {
    if (this.space) this.ui.spaceGroupBy = by;
    else this.ui.groupBy = by;
    this.ui.save();
  }

  /** On a topic's page, its canvas's frames and the frame each task's card sits in. */
  readonly frameKeys = $derived.by<FrameKeys | undefined>(() => {
    if (!this.topic || this.groupBy !== 'frame') return undefined;
    const r = this.session.replica;
    const canvas = canvasId(this.topic.id);
    const frames = framesOn(r, canvas);
    const inFrame = new Map(cardsOn(r, canvas).map((c) => [c.task.id, frameOf(frames, c.rect)?.frame.id ?? null]));
    return { frames: frames.map((f) => ({ id: f.frame.id, name: f.frame.name })), of: (t) => inFrame.get(t.id) ?? null };
  });

  /** On a space's page, its topics to group by. While it's filtered, only the ones with a task that fits. */
  private readonly topicsHere = $derived.by<Topic[] | undefined>(() => {
    if (!this.space || this.groupBy !== 'topic') return undefined;
    const topics = this.spaceFacts.get(this.space.id)?.topics ?? [];
    return filtering(this.filters) ? topics.filter((p) => this.tasks.some((t) => t.topic_id === p.id)) : topics;
  });

  readonly groups = $derived.by<Group[]>(() =>
    groupTasks(this.tasks, this.groupBy, this.ui.subtasks, this.isOpen, this.frameKeys, this.topicsHere),
  );

  readonly columns = $derived.by<Column[]>(() => boardColumns(this.tasks, this.groupBy, this.ui.subtasks, this.filters.status));

  /** Whether the board gives a task a card of its own. */
  hasCard(id: string): boolean {
    return this.columns.some((c) => c.tasks.some((i) => i.id === id));
  }

  /** The list's rows, top to bottom. */
  private readonly rows = $derived.by<ListRow[]>(() => this.groups.flatMap((g) => g.rows));

  /** What J and K go through, in reading order: the list's rows by key, or the board's cards by task. */
  readonly order = $derived.by<string[]>(() =>
    this.ui.view === 'board' ? this.columns.flatMap((c) => c.tasks.map((i) => i.id)) : this.rows.map((r) => r.key),
  );

  /** The key of the list's selected row: the one picked, or the task's own where it has a copy too. */
  readonly selectedRow = $derived.by<string | null>(() => {
    const mine = this.rows.filter((r) => r.task.id === this.ui.selected);
    return (mine.find((r) => r.key === this.ui.selectedRow) ?? mine.find((r) => !r.copy))?.key ?? null;
  });

  /** Selects the next row or card, or with -1 the one before. */
  move(step: number): void {
    const board = this.ui.view === 'board';
    const to = moveSelection(this.order, board ? this.ui.selected : this.selectedRow, step);
    const row = board ? undefined : this.rows.find((r) => r.key === to);
    if (row) this.ui.selectRow(row.task.id, row.key);
    else this.ui.selected = to;
  }

  readonly title = $derived.by(() => (this.topic ? this.topic.name : 'Inbox'));

  readonly topicProgress = $derived.by<Map<string, Progress>>(() =>
    new Map(this.topics.map((p) => [p.id, topicProgress(p, this.allTasks)])),
  );

  /** Checklist items done out of all, by task id. */
  readonly checklists = $derived.by<Map<string, Progress>>(() =>
    checklistCounts(this.session.replica.checkitems.values()),
  );

  /** Every running timer, the one started last first. */
  readonly timers = $derived.by<TimeEntry[]>(() => runningEntries(this.session.replica.timeentries.values()));

  /** The timer started last, if any runs. */
  readonly running = $derived<TimeEntry | null>(this.timers[0] ?? null);

  /** A task's running timer, if it's timed. */
  timerOn(taskId: string): TimeEntry | null {
    return this.timers.find((e) => e.task_id === taskId) ?? null;
  }

  private readonly allTopicNotes = $derived.by(() =>
    this.topic ? notesIn(this.liveOwn(), this.topic.id) : [],
  );

  /** The open topic's notes that fit the filter on labels. */
  readonly topicNotes = $derived.by(() => this.noted(this.allTopicNotes));

  /** All the notes of the page showing, before its filter. */
  readonly pageNotes = $derived.by<Task[]>(() => [...this.allTopicNotes, ...this.allSpaceNotes.flatMap((g) => g.notes)]);

  /** Tasks and notes not archived themselves or with their parent. */
  private liveOwn(): Task[] {
    const r = this.session.replica;
    return [...r.tasks.values()].filter((t) => !ownArchived(t, r));
  }

  /** The notes of the space whose page shows, its topics' included, that fit the filter on labels. */
  readonly spaceNotes = $derived.by<NoteGroup[]>(() =>
    this.allSpaceNotes.map((g) => ({ ...g, notes: this.noted(g.notes) })).filter((g) => g.notes.length),
  );
  private readonly allSpaceNotes = $derived.by<NoteGroup[]>(() => {
    const id = this.ui.page === 'space' ? this.ui.space : null;
    if (!id) return [];
    const r = this.session.replica;
    const topics = this.spaceFacts.get(id)?.topics ?? [];
    return spaceNotesIn(this.liveOwn(), id, topics, r);
  });

  /** The task the running timer is on. */
  readonly runningTask = $derived.by<Task | null>(() => {
    const id = this.running?.task_id;
    const i = id ? this.session.replica.tasks.get(id) : undefined;
    return i && !i.deleted ? i : null;
  });

  /** Time by task id, as of the last minute tick. */
  readonly times = $derived.by<Map<string, TaskTime>>(() =>
    taskTimes(this.session.replica.timeentries.values(), this.session.replica.tasks.values(), this.now.getTime()),
  );

  /** Time by topic id, as of the last minute tick. */
  readonly topicTimes = $derived.by<Map<string, number>>(() =>
    topicTimes(this.session.replica.timeentries.values(), this.session.replica.tasks, this.now.getTime()),
  );

  /** The habit day: today until 4 AM tomorrow. */
  readonly day = $derived.by(() => habitDay(this.now));
  /** The day his weeks start on, 0 Sunday to 6 Saturday: Monday until he picks one. */
  readonly weekStart = $derived.by(() => weekStartOf(this.session.replica));

  /** Live habits, in order. */
  readonly habits = $derived.by<Habit[]>(() => activeHabits(this.session.replica.habits.values()));

  /** Each habit's streaks as of today. */
  readonly habitStats = $derived.by<Map<string, Stats>>(
    () => new Map(this.habits.map((h) => [h.id, habitStats(this.session.replica, h, this.day)])),
  );

  /** Live spaces: active, then someday, then archived. */
  readonly spaces = $derived.by<Space[]>(() => sortedSpaces(this.session.replica.spaces.values()));

  /** What each space holds, as of the last minute tick. */
  readonly spaceFacts = $derived.by<Map<string, Facts>>(() => {
    const r = this.session.replica;
    return spaceFacts(
      {
        topics: r.topics,
        spaces: r.spaces,
        moreSpaces: r.moreSpaces,
        tasks: r.tasks.values(),
        archive: r,
        habits: r.habits.values(),
        checkins: r.checkins.values(),
        timeentries: r.timeentries.values(),
      },
      this.spaces,
      this.now.getTime(),
    );
  });

  /** Topics made before every topic had a space. */
  readonly unsortedTopics = $derived(this.topics.filter((p) => unsorted(p, this.session.replica)));

  constructor(session: Session, ui: Ui) {
    this.session = session;
    this.ui = ui;
    ui.opensIn = () => ({ topic: topicViewOf(session.replica), space: spaceViewOf(session.replica) });
  }

  /** Starts the minute tick; returns a stop function. */
  tick(): () => void {
    const t = setInterval(() => (this.now = new Date()), 60_000);
    return () => clearInterval(t);
  }

  key(i: Task): string {
    return taskKey(i);
  }

  /** A task by its short id, however it's typed, or by the id it had before those. */
  findByKey(key: string): Task | undefined {
    const short = readShortId(key);
    const old = key.trim().toUpperCase();
    const tasks = [...this.session.replica.tasks.values()].filter((t) => !t.deleted);
    return (short ? tasks.find((t) => t.short_id === short) : undefined) ?? tasks.find((t) => t.old_id === old);
  }

  /** Every label, by name. */
  readonly labels = $derived.by<Label[]>(() =>
    [...this.session.replica.labels.values()].filter((l) => !l.deleted).sort((a, b) => a.name.localeCompare(b.name)),
  );

  /** Topics a task can move to: live ones, and its own even if archived. */
  topicsFor(i: Task): Topic[] {
    const r = this.session.replica;
    return visible(r.topics.values()).filter((p) => !topicArchived(p, r) || p.id === i.topic_id);
  }

  /** Live subtasks, in list order. */
  childrenOf(i: Task): Task[] {
    return [...this.session.replica.tasks.values()]
      .filter((x) => !x.deleted && x.parent_id === i.id)
      .sort((a, b) => (a.position < b.position ? -1 : a.position > b.position ? 1 : a.created - b.created));
  }

  /** A task's parent, while it's live. */
  parentOf(i: Task): Task | undefined {
    const p = i.parent_id ? this.session.replica.tasks.get(i.parent_id) : undefined;
    return p && !p.deleted ? p : undefined;
  }

  /** Folds the subtasks under a row away, or shows them again. */
  fold(key: string, folded: boolean): void {
    this.opened.set(key, !folded);
  }

  /**
   * Left and Right on the selected row: Right shows a parent's subtasks,
   * Left folds them, and Left on a subtask selects its parent. False
   * when the key does nothing there.
   */
  foldSelected(key: 'ArrowLeft' | 'ArrowRight'): boolean {
    const row = this.rows.find((r) => r.key === this.selectedRow);
    if (!row) return false;
    if (row.kids) {
      const fold = key === 'ArrowLeft';
      if (this.isOpen(row.key) !== fold) return false;
      this.fold(row.key, fold);
      return true;
    }
    if (row.under && key === 'ArrowLeft' && row.task.parent_id) {
      this.ui.selectRow(row.task.parent_id, row.under);
      return true;
    }
    return false;
  }

  labelsOf(i: Task): Label[] {
    return i.labels.flatMap((id) => {
      const l = this.session.replica.labels.get(id);
      return l && !l.deleted ? [l] : [];
    });
  }

  /** A task's checklist, in order. */
  checklistOf(i: Task): CheckItem[] {
    return itemsOf(this.session.replica.checkitems.values(), i.id);
  }

  /** A task's checklist done out of all, or null with no checklist. */
  checklistProgressOf(i: Task): Progress | null {
    return this.checklists.get(i.id) ?? null;
  }

  /** A task's time, or null when none is tracked. */
  timeOf(i: Task): TaskTime | null {
    return this.times.get(i.id) ?? null;
  }

  /** A task's time entries, newest first. */
  timeEntriesOf(i: Task): TimeEntry[] {
    return entriesOf(this.session.replica.timeentries.values(), i.id);
  }

  /** Time on a topic's tasks, in ms. */
  topicTimeOf(p: Topic): number {
    return this.topicTimes.get(p.id) ?? 0;
  }

  progressOf(i: Task): Progress | null {
    return subProgress(i, this.liveTasks);
  }

  topicOf(i: Task): Topic | undefined {
    const p = i.topic_id ? this.session.replica.topics.get(i.topic_id) : undefined;
    return p && !p.deleted ? p : undefined;
  }

  /**
   * Where a task sits, for its row or card: its topic, or with no topic the
   * main space, saying how many more there are.
   */
  homeOf(i: Task): Home | undefined {
    const r = this.session.replica;
    const topic = this.topicOf(i);
    if (topic) return { name: topic.name, icon: 'projects', topic: true };
    const [main, ...rest] = taskSpaces(i, r).filter((a) => a.state !== 'archived');
    if (!main) return undefined;
    const icon = main.icon && iconPath(main.icon) ? main.icon : 'target';
    return { name: rest.length ? `${main.name} +${rest.length}` : main.name, icon, topic: false };
  }

  /** The newest agent mark on a task. */
  markOf(i: Task): AgentEdit | undefined {
    return this.marks.get(i.id)?.[0];
  }
}
