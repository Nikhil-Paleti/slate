// The live figures the screens draw from: the session's data, filtered and
// grouped by what the Ui says is showing. Everything here is $derived, so
// it reruns only when the rows or the choices it reads change.

import { iconPath, type Accent, type IconName } from 'mica';
import { SvelteMap } from 'svelte/reactivity';
import { ownArchived, projectArchived, taskArchived } from './archive';
import { topicClosed, topicClosedAt } from './closing';
import { taskAreas, topicAreas } from './areas';
import { canvasId, cardsOn, frameOf, framesOn } from './canvas';
import { checklistCounts, itemsOf } from './checklist';
import { themeOf, topicTheme } from './color';
import { filterOptions, filtering, fits, type FilterKind, type FilterOption, type Filters } from './filters';
import { activeHabits, habitDay, habitStats, type Stats } from './habits';
import { goneSpaces, interestFacts, sortedInterests, type Facts } from './interests';
import { moveSelection } from './keys';
import type { AgentEdit } from './persist';
import type { Session } from './session.svelte';
import { weekStartOf, areaViewOf, expandSubtasksOf, topicViewOf } from './settings';
import { entriesOf, taskTimes, projectTimes, runningEntries, type TaskTime } from './time';
import { isNote, type CheckItem, type Habit, type Interest, type Task, type Label, type Project, type Space, type TimeEntry } from './types';
import { unsorted } from './topics';
import type { Ui, View } from './ui.svelte';
import {
  agentMarks,
  boardColumns,
  deletedSpaces,
  groupTasks,
  isClosed,
  interestNotesIn,
  notesIn,
  taskKey,
  tasksIn,
  projectProgress,
  sortedSpaces,
  subProgress,
  visible,
  type Column,
  type FrameKeys,
  type Group,
  type ListRow,
  type GroupBy,
  type Progress,
  type SpaceChoice,
} from './view';
import { weekOf, type Week } from './week';

/** Where a task sits: a topic, or an area right in. */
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

  readonly spaces = $derived.by(() => sortedSpaces(this.session.replica.spaces.values()));

  /** The space showing: the saved choice if it still exists, else the first. */
  readonly space = $derived.by<SpaceChoice | null>(() => {
    const chosen = this.ui.space;
    if (chosen === 'all') return 'all';
    if (chosen && this.spaces.some((s) => s.id === chosen)) return chosen;
    return this.spaces[0]?.id ?? null;
  });

  readonly spaceName = $derived.by(() =>
    this.space === 'all' ? 'All' : (this.spaces.find((s) => s.id === this.space)?.name ?? ''),
  );

  readonly marks = $derived.by<Map<string, AgentEdit[]>>(() =>
    agentMarks(this.session.replica.agentEdits.values()),
  );

  /** Live projects in the space showing; archived ones stay out. */
  readonly projects = $derived.by<Project[]>(() =>
    this.space
      ? visible(this.session.replica.projects.values(), this.space).filter(
          (p) => !projectArchived(p, this.session.replica),
        )
      : [],
  );

  /** Closed projects in the space showing: archived, done or canceled, or closed with their interests. */
  readonly closedTopics = $derived.by<Project[]>(() =>
    this.space
      ? visible(this.session.replica.projects.values(), this.space).filter((p) => topicClosed(p, this.session.replica))
      : [],
  );

  /** The open project's tasks and notes archived on their own (or with their parent). */
  readonly projectArchived = $derived.by<Task[]>(() => {
    const p = this.project;
    if (!p) return [];
    const r = this.session.replica;
    return [...r.tasks.values()].filter((t) => !t.deleted && t.project_id === p.id && ownArchived(t, r));
  });

  /** An interest's closed projects, and archived work homed on it, in the space showing. */
  archivedOfInterest(id: string): { projects: Project[]; tasks: Task[] } {
    const r = this.session.replica;
    const space = this.space;
    if (!space) return { projects: [], tasks: [] };
    const inSpace = (s: string | null) => space === 'all' || s === space;
    const projects = [...r.projects.values()].filter(
      (p) => !p.deleted && topicClosedAt(p) !== null && inSpace(p.space_id) && topicAreas(p, r).some((a) => a.id === id),
    );
    const tasks = [...r.tasks.values()].filter((t) => {
      if (t.deleted || !inSpace(t.space_id) || !ownArchived(t, r)) return false;
      const project = t.project_id ? r.projects.get(t.project_id) : undefined;
      // Work in an archived project goes with the project's row.
      if (project && !project.deleted && project.archived_at != null) return false;
      return taskAreas(t, r).some((a) => a.id === id);
    });
    return { projects, tasks };
  }

  readonly project = $derived.by(() =>
    this.ui.project ? (this.session.replica.projects.get(this.ui.project) ?? null) : null,
  );

  /** The area whose own page shows. */
  readonly area = $derived.by<Interest | null>(() => {
    const area = this.ui.page === 'interest' && this.ui.interest ? this.session.replica.interests.get(this.ui.interest) : undefined;
    return area && !area.deleted ? area : null;
  });

  /**
   * The theme of the area or topic whose page is open; a task opened from
   * that page stays in it. Undefined on every other page, and for one with
   * no color.
   */
  readonly openTheme = $derived.by<Accent | undefined>(() => {
    const { ui } = this;
    const r = this.session.replica;
    if (ui.at === 'tasks') return this.project && !this.project.deleted ? topicTheme(this.project, r) : undefined;
    const area = ui.at === 'interest' && ui.interest ? r.interests.get(ui.interest) : undefined;
    return area && !area.deleted ? themeOf(area.color) : undefined;
  });

  /** Tasks in the space showing, archived ones too. */
  readonly allSpaceTasks = $derived.by<Task[]>(() =>
    this.space
      ? tasksIn(
          this.session.replica.tasks.values(),
          this.space,
          deletedSpaces(this.session.replica.spaces.values()),
        )
      : [],
  );

  /** Live tasks, in the space showing: archived work stays out of everyday views. */
  readonly spaceTasks = $derived.by<Task[]>(() =>
    this.allSpaceTasks.filter((t) => !taskArchived(t, this.session.replica)),
  );

  /** The page the filters are on: a project's or an interest's id, or the Inbox of the space showing. */
  private readonly filterPage = $derived.by(() =>
    this.ui.project ?? (this.ui.page === 'interest' && this.ui.interest ? this.ui.interest : `inbox ${this.space ?? ''}`),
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
   * topic, in the same areas throughout, and an area's canvas has only its own work.
   */
  filterKinds(view: View): FilterKind[] {
    if (view === 'notes') return ['label'];
    const kinds: FilterKind[] = ['status', 'priority', 'due', 'label'];
    if (this.project || view === 'canvas') return kinds;
    return [...kinds, this.area ? 'topic' : 'area'];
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
    const home = this.project ?? this.area;
    return home ? cardsOn(this.session.replica, canvasId(home.id)).map((c) => c.task) : [];
  });

  /** Whether the page showing would list this, but for its filters. A canvas only fades what doesn't fit. */
  hides(id: string): boolean {
    if ((this.ui.page !== 'tasks' && !this.area) || this.ui.view === 'canvas') return false;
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

  /** The tasks the page showing holds, before its filters. */
  readonly pool = $derived.by<Task[]>(() => {
    const p = this.project;
    // A project's own page shows its work even while the project is archived.
    if (p) return this.allSpaceTasks.filter((i) => i.project_id === p.id && !ownArchived(i, this.session.replica));
    if (this.area) return this.interestFacts.get(this.area.id)?.tasks ?? [];
    return this.spaceTasks;
  });

  /** An area's page leaves its closed work out, under its topics, until a status filter is on. */
  private readonly inSight = $derived.by<Task[]>(() =>
    this.area && !filtering(this.filters, ['status']) ? this.pool.filter((t) => !isClosed(t)) : this.pool,
  );

  readonly tasks = $derived.by<Task[]>(() =>
    filtering(this.filters) ? this.inSight.filter((t) => fits(t, this.filters, this.session.replica, this.now)) : this.inSight,
  );

  /**
   * Why the list is empty, when it is: still loading, no space made yet, nothing added yet,
   * nothing the filters let through though there's work, or all of that done.
   */
  readonly empty = $derived.by<'reload' | 'loading' | 'no-spaces' | 'none' | 'filtered' | 'done' | null>(() => {
    if (this.tasks.length) return null;
    if (!this.session.loaded) return this.session.reload ? 'reload' : 'loading';
    if (!this.spaces.length) return 'no-spaces';
    if (!this.pool.length) return 'none';
    return this.pool.every(isClosed) ? 'done' : 'filtered';
  });

  /** The list's rows he opened (true) or folded (false), by key. Not saved: the rest go by his setting. */
  private readonly opened = new SvelteMap<string, boolean>();
  /** Whether subtasks show until he folds them, from his settings. */
  readonly expandSubtasks = $derived.by<boolean>(() => expandSubtasksOf(this.session.replica));
  /** Whether a row's subtasks show under it. */
  readonly isOpen = (key: string): boolean => this.opened.get(key) ?? this.expandSubtasks;

  /** What the page's rows group by: by frame only on a topic's list, else by status in its place. An area has its own. */
  readonly groupBy = $derived.by<GroupBy>(() => {
    if (this.area) return this.ui.areaGroupBy === 'topic' && this.ui.view === 'board' ? 'status' : this.ui.areaGroupBy;
    return this.ui.groupBy === 'frame' && !(this.project && this.ui.layout !== 'board') ? 'status' : this.ui.groupBy;
  });

  group(by: GroupBy): void {
    if (this.area) this.ui.areaGroupBy = by;
    else this.ui.groupBy = by;
    this.ui.save();
  }

  /** On a project's page, its canvas's frames and the frame each task's card sits in. */
  readonly frameKeys = $derived.by<FrameKeys | undefined>(() => {
    if (!this.project || this.groupBy !== 'frame') return undefined;
    const r = this.session.replica;
    const canvas = canvasId(this.project.id);
    const frames = framesOn(r, canvas);
    const inFrame = new Map(cardsOn(r, canvas).map((c) => [c.task.id, frameOf(frames, c.rect)?.frame.id ?? null]));
    return { frames: frames.map((f) => ({ id: f.frame.id, name: f.frame.name })), of: (t) => inFrame.get(t.id) ?? null };
  });

  /** On an area's page, its topics to group by. While it's filtered, only the ones with a task that fits. */
  private readonly topicsHere = $derived.by<Project[] | undefined>(() => {
    if (!this.area || this.groupBy !== 'topic') return undefined;
    const topics = this.interestFacts.get(this.area.id)?.projects ?? [];
    return filtering(this.filters) ? topics.filter((p) => this.tasks.some((t) => t.project_id === p.id)) : topics;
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

  readonly title = $derived.by(() => (this.project ? this.project.name : 'Inbox'));

  readonly projectProgress = $derived.by<Map<string, Progress>>(() =>
    new Map(this.projects.map((p) => [p.id, projectProgress(p, this.allSpaceTasks)])),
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

  /** Live notes, in the space showing. Task views never show these. */
  readonly spaceNotes = $derived.by<Task[]>(() => {
    const gone = deletedSpaces(this.session.replica.spaces.values());
    const space = this.space;
    if (!space) return [];
    return [...this.session.replica.tasks.values()].filter(
      (t) =>
        isNote(t) &&
        !t.deleted &&
        !taskArchived(t, this.session.replica) &&
        (space === 'all' || t.space_id === space) &&
        !(t.space_id && gone.has(t.space_id)),
    );
  });

  private readonly allProjectNotes = $derived.by(() =>
    this.project ? notesIn(this.liveOwn(), this.project.id) : { open: [], done: [] },
  );

  /** The open project's notes, open then done, that fit the filter on labels. */
  readonly projectNotes = $derived.by(() => ({
    open: this.noted(this.allProjectNotes.open),
    done: this.noted(this.allProjectNotes.done),
  }));

  /** All the notes of the page showing, before its filter. */
  readonly pageNotes = $derived.by<Task[]>(() => {
    const { open, done } = this.allProjectNotes;
    const area = this.allInterestNotes;
    return [...open, ...done, ...area.groups.flatMap((g) => g.notes), ...area.done];
  });

  /** Tasks and notes not archived themselves or with their parent. */
  private liveOwn(): Task[] {
    const r = this.session.replica;
    return [...r.tasks.values()].filter((t) => !ownArchived(t, r));
  }

  /** The notes of the interest whose page shows, its projects' included, in the space showing, that fit the filter on labels. */
  readonly interestNotes = $derived.by<ReturnType<typeof interestNotesIn>>(() => ({
    groups: this.allInterestNotes.groups.map((g) => ({ ...g, notes: this.noted(g.notes) })).filter((g) => g.notes.length),
    done: this.noted(this.allInterestNotes.done),
  }));
  private readonly allInterestNotes = $derived.by<ReturnType<typeof interestNotesIn>>(() => {
    const id = this.ui.page === 'interest' ? this.ui.interest : null;
    if (!id || !this.space) return { groups: [], done: [] };
    const r = this.session.replica;
    const projects = this.interestFacts.get(id)?.projects ?? [];
    return interestNotesIn(this.liveOwn(), id, projects, this.space, deletedSpaces(r.spaces.values()), r);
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

  /** Time by project id, as of the last minute tick. */
  readonly projectTimes = $derived.by<Map<string, number>>(() =>
    projectTimes(this.session.replica.timeentries.values(), this.session.replica.tasks, this.now.getTime()),
  );

  /** The habit day: today until 4 AM tomorrow. */
  readonly day = $derived.by(() => habitDay(this.now));
  /** The day his weeks start on, 0 Sunday to 6 Saturday: Monday until he picks one. */
  readonly weekStart = $derived.by(() => weekStartOf(this.session.replica));

  /** Live habits in the space showing, in order. */
  readonly habits = $derived.by<Habit[]>(() =>
    this.space
      ? activeHabits(this.session.replica.habits.values(), this.space === 'all' ? null : this.space)
      : [],
  );

  /** Each habit's streaks as of today. */
  readonly habitStats = $derived.by<Map<string, Stats>>(
    () => new Map(this.habits.map((h) => [h.id, habitStats(this.session.replica, h, this.day)])),
  );

  /** Live interests: active, then someday, then archived. */
  readonly interests = $derived.by<Interest[]>(() => sortedInterests(this.session.replica.interests.values()));

  /** What each interest holds in the space showing, as of the last minute tick. */
  readonly interestFacts = $derived.by<Map<string, Facts>>(() => {
    const r = this.session.replica;
    return interestFacts(
      {
        projects: r.projects,
        interests: r.interests,
        moreAreas: r.moreAreas,
        tasks: r.tasks.values(),
        archive: r,
        habits: r.habits.values(),
        checkins: r.checkins.values(),
        timeentries: r.timeentries.values(),
      },
      this.interests,
      this.space ?? 'all',
      this.now.getTime(),
      goneSpaces(r),
    );
  });

  /** Each space's week against his hours, as of the last minute tick. */
  readonly weeks = $derived.by<Map<string, Week>>(
    () => new Map(this.spaces.map((s) => [s.id, weekOf(this.session.replica, s.id, this.day, this.now.getTime())])),
  );

  /** Interests with something in the space showing, or with nothing in any space yet. */
  readonly spaceInterests = $derived.by<Interest[]>(() => {
    const space = this.space;
    return this.interests.filter((i) => {
      const f = this.interestFacts.get(i.id);
      return space === 'all' || !f || !f.spaces.length || (space !== null && f.spaces.includes(space));
    });
  });

  /** Topics made before every topic had an area, in the space showing. */
  readonly unsortedTopics = $derived(this.projects.filter((p) => unsorted(p, this.session.replica)));

  constructor(session: Session, ui: Ui) {
    this.session = session;
    this.ui = ui;
    ui.opensIn = () => ({ topic: topicViewOf(session.replica), area: areaViewOf(session.replica) });
  }

  /** Starts the minute tick; returns a stop function. */
  tick(): () => void {
    const t = setInterval(() => (this.now = new Date()), 60_000);
    return () => clearInterval(t);
  }

  key(i: Task): string {
    return taskKey(i, this.session.replica.spaces as ReadonlyMap<string, Space>);
  }

  /** A task by its "WRK-41" name, in any space. */
  findByKey(key: string): Task | undefined {
    const m = /^([A-Z][A-Z0-9]{0,4})-(\d+)$/.exec(key);
    if (!m) return undefined;
    const space = this.spaces.find((s) => s.key === m[1]);
    if (!space) return undefined;
    const n = Number(m[2]);
    for (const i of this.session.replica.tasks.values()) {
      if (!i.deleted && i.space_id === space.id && i.number === n) return i;
    }
    return undefined;
  }

  /** Labels that can go on a task: its space's and the shared ones. */
  labelsFor(i: Task): Label[] {
    return [...this.session.replica.labels.values()]
      .filter((l) => !l.deleted && (l.space_id === null || l.space_id === i.space_id))
      .sort((a, b) => a.name.localeCompare(b.name));
  }

  /** Projects a task can move to: live ones, and its own even if archived. */
  projectsFor(i: Task): Project[] {
    const r = this.session.replica;
    return i.space_id
      ? visible(r.projects.values(), i.space_id).filter((p) => !projectArchived(p, r) || p.id === i.project_id)
      : [];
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

  /** Time on a project's tasks, in ms. */
  projectTimeOf(p: Project): number {
    return this.projectTimes.get(p.id) ?? 0;
  }

  progressOf(i: Task): Progress | null {
    return subProgress(i, this.spaceTasks);
  }

  projectOf(i: Task): Project | undefined {
    const p = i.project_id ? this.session.replica.projects.get(i.project_id) : undefined;
    return p && !p.deleted ? p : undefined;
  }

  /**
   * Where a task sits, for its row or card: its topic, or with no topic the
   * main area, saying how many more there are.
   */
  homeOf(i: Task): Home | undefined {
    const r = this.session.replica;
    const topic = this.projectOf(i);
    if (topic) return { name: topic.name, icon: 'projects', topic: true };
    const [main, ...rest] = taskAreas(i, r).filter((a) => a.state !== 'archived');
    if (!main) return undefined;
    const icon = main.icon && iconPath(main.icon) ? main.icon : 'target';
    return { name: rest.length ? `${main.name} +${rest.length}` : main.name, icon, topic: false };
  }

  /** The newest agent mark on a task. */
  markOf(i: Task): AgentEdit | undefined {
    return this.marks.get(i.id)?.[0];
  }
}
