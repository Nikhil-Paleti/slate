// What the person is looking at: page, view, layout, grouping, and which
// task is selected. Kept in localStorage so the app reopens where it was.

import { toast } from 'mica';
import { CALENDAR_VIEWS, type CalendarView } from './calendar';
import type { Home } from './canvas';
import { filtering, knownFilters, type Filters } from './filters';
import type { SpaceView, Priority, TaskStatus, TopicView } from './types';
import type { GroupBy, SubtaskMode } from './view';

const KEY = 'slate.ui';

/** How the open task changes: a level in or out, or to its neighbor. */
export type Move = 'in' | 'out' | 'next' | 'previous';

/** A canvas belongs to a topic or a space, so elsewhere 'canvas' shows the list. */
export type Layout = TopicView;
/** A page's view in the bar's switch. */
export type View = Layout | 'notes';
/** Today, upcoming, the calendar, tasks (the Inbox or one topic), habits, the spaces with their topics, one space, the topics still to sort, the archive, or a review of a period. */
export type Page = 'today' | 'upcoming' | 'calendar' | 'tasks' | 'habits' | 'spaces' | 'space' | 'sort' | 'archive' | 'review';
const PAGES: readonly string[] = ['today', 'upcoming', 'calendar', 'tasks', 'habits', 'spaces', 'space', 'sort', 'archive', 'review'];
/** The sections of Settings, in their order there. */
export type SettingsSection = 'tasks' | 'spaces' | 'day' | 'theme' | 'archive' | 'device';
const SETTINGS_SECTIONS: readonly string[] = ['tasks', 'spaces', 'day', 'theme', 'archive', 'device'];
/** The phone's tabs. A topic's page is under Spaces there. */
export type Tab = 'today' | 'calendar' | 'tasks' | 'habits' | 'spaces';

/** A dialog about a topic, a space or a task's spaces, open over any page. */
export type Ask =
  | { kind: 'new-topic'; space: string | null }
  | { kind: 'task-spaces'; id: string }
  | { kind: 'edit-topic' | 'topic-spaces' | 'make-space' | 'close-topic'; id: string }
  | { kind: 'new-space' }
  | { kind: 'close-space' | 'delete-space'; id: string };

interface Saved {
  topic: string | null;
  layout: Layout;
  /** The view of each topic he switched away from the default, by its id. */
  topicViews?: Record<string, TopicView>;
  /** The same for spaces. */
  spaceViews?: Record<string, SpaceShown>;
  groupBy: GroupBy;
  spaceGroupBy?: GroupBy;
  /** The filters left on, by the page they're on (see Screen.filters). */
  filters?: Record<string, Filters>;
  page: Page;
  /** Settings is open over it, on this section. */
  settings?: SettingsSection | null;
  /** The space whose page shows. */
  space?: string | null;
  subtasks: SubtaskMode;
  panelWidth: number;
  /** Spaces whose topics show in the sidebar, on this device. */
  unfolded?: string[];
  /** The Calendar's view. */
  calendarView?: CalendarView;
  calendarInbox?: boolean;
  calendarTracked?: boolean;
}

const TOPIC_VIEWS: readonly TopicView[] = ['list', 'board', 'canvas'];
/** A space can be left on a board too, though pages don't open on one by default. */
type SpaceShown = SpaceView | 'board';
const SPACE_VIEWS: readonly SpaceShown[] = ['tasks', 'board', 'canvas'];

/** The entries of a saved map whose value is a view this app has. */
function known<V extends string>(saved: unknown, views: readonly V[]): Record<string, V> {
  if (typeof saved !== 'object' || saved === null) return {};
  return Object.fromEntries(Object.entries(saved).filter(([, v]) => views.includes(v as V))) as Record<string, V>;
}

/** The names from before areas became spaces. */
const OLD_PAGES: Record<string, string> = { interest: 'space', interests: 'spaces', projects: 'spaces', spaces: 'tasks' };

/** What was saved, by today's names: areas were interests in it, and topics projects. */
function renamed(saved: Record<string, unknown>): Record<string, unknown> {
  if ('topic' in saved) return saved;
  const { project, interest, areaViews, areaGroupBy, page, settings, filters, ...rest } = saved;
  const byPage = typeof filters === 'object' && filters !== null ? Object.entries(filters as Record<string, object>) : [];
  return {
    ...rest,
    topic: project,
    space: interest,
    spaceViews: areaViews,
    spaceGroupBy: areaGroupBy,
    page: OLD_PAGES[String(page)] ?? page,
    settings: settings === 'areas' ? 'spaces' : settings,
    filters: Object.fromEntries(
      byPage.map(([id, on]) => [id, Object.fromEntries(Object.entries(on ?? {}).map(([kind, v]) => [kind === 'area' ? 'space' : kind, v]))]),
    ),
  };
}

/** Each page's saved filters, less any this app doesn't have. */
function savedFilters(saved: unknown): Record<string, Filters> {
  if (typeof saved !== 'object' || saved === null) return {};
  const pages = Object.entries(saved).map(([page, filters]) => [page, knownFilters(filters)] as const);
  return Object.fromEntries(pages.filter(([, filters]) => filtering(filters)));
}

/** `views` with `id` on `view`, or following the default again when that's what it is. */
function switched<V>(views: Record<string, V>, id: string, view: V, usual: V): Record<string, V> {
  const { [id]: _, ...rest } = views;
  return view === usual ? rest : { ...rest, [id]: view };
}

export class Ui {
  /** A topic picked in the sidebar; the Inbox shows while there's none. */
  topic = $state<string | null>(null);
  /** The Inbox's layout: list or board. */
  viewLayout = $state<Layout>('list');
  /** The views topics and spaces open in, from his settings: the screen says. */
  opensIn: () => { topic: TopicView; space: SpaceView } = () => ({ topic: 'canvas', space: 'canvas' });
  /** Topics he switched to another view than the default, in this browser. */
  #topicViews = $state.raw<Record<string, TopicView>>({});
  /** The same for spaces. */
  #spaceViews = $state.raw<Record<string, SpaceShown>>({});
  /** The layout showing: a topic page's own, or the views' one. */
  get layout(): Layout {
    return this.topic ? (this.#topicViews[this.topic] ?? this.opensIn().topic) : this.viewLayout;
  }
  set layout(next: Layout) {
    if (this.topic) this.#topicViews = switched(this.#topicViews, this.topic, next, this.opensIn().topic);
    else this.viewLayout = next;
  }
  groupBy = $state<GroupBy>('status');
  /** What spaces' lists group by: their topics, until he picks another. */
  spaceGroupBy = $state<GroupBy>('topic');
  /** The filters he left on, by page: they stay until he clears them, in this browser. */
  #filters = $state.raw<Record<string, Filters>>({});
  filtersOn(page: string): Filters {
    return this.#filters[page] ?? {};
  }
  setFilters(page: string, filters: Filters): void {
    const { [page]: _, ...rest } = this.#filters;
    this.#filters = filtering(filters) ? { ...rest, [page]: filters } : rest;
    this.save();
  }
  /** Subtasks under their parent, or each on its own. */
  subtasks = $state<SubtaskMode>('nested');
  page = $state<Page>('tasks');
  #notes = $state(false);
  /** What a topic's or a space's page shows: its notes, or its tasks, which a space can show on a board or its canvas. */
  get pageTab(): SpaceShown | 'notes' {
    if (this.#notes) return 'notes';
    if (this.page !== 'space' || !this.space) return 'tasks';
    return this.#spaceViews[this.space] ?? this.opensIn().space;
  }
  /** A space remembers the view he left it on. Notes are never what a page opens on. */
  set pageTab(tab: SpaceShown | 'notes') {
    this.#notes = tab === 'notes';
    if (tab === 'notes' || this.page !== 'space' || !this.space) return;
    this.#spaceViews = switched(this.#spaceViews, this.space, tab, this.opensIn().space);
    this.save();
  }
  /** Notes or not, where there's no canvas to choose: leaves the space's view as it is. */
  showNotes(on: boolean): void {
    this.#notes = on;
  }
  /** A space's page is showing. */
  private get onSpace(): boolean {
    return this.page === 'space' && this.space !== null;
  }
  /** The view the bar's switch is on: a page's layout, or a topic's or a space's notes. */
  get view(): View {
    if (this.#notes && (this.topic || this.onSpace)) return 'notes';
    if (this.onSpace) return this.pageTab === 'tasks' ? 'list' : this.pageTab;
    return this.layout === 'canvas' && !this.topic ? 'list' : this.layout;
  }
  showAs(view: View): void {
    this.#notes = view === 'notes';
    if (this.onSpace && view !== 'notes') this.pageTab = view === 'list' ? 'tasks' : view;
    else if (view !== 'notes') this.layout = view;
    this.save();
  }
  /** How wide the task or habit panel is when it sits beside the list (wide screens), in px. */
  panelWidth = $state(560);
  /** Spaces whose topics show in the sidebar; every one starts folded. */
  unfolded = $state<string[]>([]);
  tab = $state<Tab>('today');
  /** The Calendar shows a day, three days or a week. */
  calendarView = $state<CalendarView>('week');
  /** Whether the Calendar shows what isn't planned beside the grid, to drag tasks from. */
  calendarInbox = $state(true);
  /** Whether the Calendar lays tracked time over the grid. */
  calendarTracked = $state(false);
  #selected = $state<string | null>(null);
  /** The page `selected` was picked on, as `here` names it. */
  #selectedAt = $state('');
  /** The row the keyboard is on. */
  get selected(): string | null {
    return this.#selected;
  }
  set selected(id: string | null) {
    this.#selected = id;
    this.#selectedAt = this.here;
    this.#row = null;
  }
  /** Which of the selected task's rows it's on, by key, where a list shows the task twice. */
  #row = $state<string | null>(null);
  get selectedRow(): string | null {
    return this.#row;
  }
  selectRow(id: string, key: string): void {
    this.selected = id;
    this.#row = key;
  }
  /** The selected row, if it was picked on the page showing now: S, P, M and E act on it. */
  get selectedHere(): string | null {
    return this.#selectedAt === this.here ? this.#selected : null;
  }
  /** The page showing, down to its topic, space and tab. */
  private get here(): string {
    return [this.page, this.topic, this.space, this.pageTab].join('|');
  }
  #open = $state<string | null>(null);
  /** The tasks the open one was reached through (its parent, a task that links to it), the last one last. */
  #trail = $state<string[]>([]);
  /** The task open, in the side bar or as a page. Opening one from inside another keeps the way back. */
  get open(): string | null {
    return this.#open;
  }
  set open(id: string | null) {
    if (id !== null) this.settings = null;
    if (id === this.#open) return;
    this.move(id === null ? 'out' : 'in', id ?? this.#open!, () => this.show(id));
  }
  /** Opens or closes with no motion, for a page that isn't a level away: a link the app starts on, a sidebar's page. */
  show(id: string | null): void {
    if (id !== null) this.settings = null;
    if (id === this.#open) return;
    this.#trail = id !== null && this.#open !== null ? [...this.#trail, this.#open] : [];
    this.#open = id;
  }
  /**
   * Shows a change of the open task: `in` to `task`, `out` of it, or `next`
   * and `previous` to it. The app puts its page motion around `change`,
   * which may then run a frame later.
   */
  move: (how: Move, task: string, change: () => void) => void = (_how, _task, change) => change();
  /**
   * Out of the open task: to the one it was opened from, or closed. `levels`
   * goes further back, and `also` is changed in the same move, like the
   * delete that closes it.
   */
  back(also?: () => void, levels = 1): void {
    if (this.#open === null) return also?.();
    this.move('out', this.#open, () => {
      const at = this.#trail.length - levels;
      this.#open = this.#trail[at] ?? null;
      this.#trail = this.#trail.slice(0, Math.max(at, 0));
      also?.();
    });
  }
  /** The next (`by` 1) or previous (-1) task in the list in place of the open one: Back from it goes to the list. */
  step(id: string, by: 1 | -1 = 1): void {
    this.move(by > 0 ? 'next' : 'previous', id, () => {
      this.#trail = [];
      this.#open = id;
      const row = this.selected === id ? this.#row : null;
      this.selected = id;
      this.#row = row;
    });
  }
  /** How many tasks deep: 1 for one opened from the page, more from inside another, 0 with none open. */
  get depth(): number {
    return this.#open === null ? 0 : this.#trail.length + 1;
  }
  /** Kept by the app: the open task covers the page, so going to any page puts it away. */
  covered = false;
  /** Any page he goes to shows, whatever covered the last one. */
  #uncover(): void {
    this.settings = null;
    if (this.covered) this.show(null);
  }
  /** The habit open in its panel. */
  habit = $state<string | null>(null);
  /** The space whose page shows. */
  space = $state<string | null>(null);
  /** The space's settings are open beside its page. */
  editingSpace = $state(false);
  /** The section Settings is on while it covers the page, which stays as it was behind it. */
  #settings = $state<SettingsSection | null>(null);
  get settings(): SettingsSection | null {
    return this.#settings;
  }
  set settings(section: SettingsSection | null) {
    if (section === this.#settings) return;
    this.#settings = section;
    this.save();
  }
  /** The page showing, for a sidebar to mark; null while Settings covers it. */
  get at(): Page | null {
    return this.settings ? null : this.page;
  }
  /** The keyboard hints show under the desktop list; ? toggles them. */
  keyHints = $state(false);
  /** Picking the topic the open or selected task goes to. */
  moving = $state(false);
  /** The ⌘K palette is open. */
  palette = $state(false);
  /** The quick-add box is open, starting with this text. */
  adding = $state<string | null>(null);
  /** The next quick-add starts as a note. */
  addingNote = $state(false);
  /**
   * The status or priority the next quick-add starts with, from a board
   * column's +; or a canvas card to link the new one to, put beside it or at `at`.
   */
  addTo = $state<{ status?: TaskStatus; priority?: Priority; beside?: { home: Home; id: string; at?: { x: number; y: number } } } | null>(null);
  /** A habit to create next: its page opens its new-item dialog and clears this. */
  creating = $state<'habit' | null>(null);
  /** The topic or space dialog that is open. */
  ask = $state<Ask | null>(null);
  /** A canvas asked to arrange itself, by its id; the canvas on screen does it and clears this. */
  arrangeAsk = $state<string | null>(null);

  constructor(private storage: Pick<Storage, 'getItem' | 'setItem'> | null = globalThis.localStorage ?? null) {
    try {
      const kept = JSON.parse(storage?.getItem(KEY) ?? 'null') as Record<string, unknown> | null;
      if (kept) {
        const saved = renamed(kept) as Partial<Saved>;
        this.topic = saved.topic ?? null;
        this.viewLayout = saved.layout === 'board' ? 'board' : 'list';
        this.#topicViews = known(saved.topicViews, TOPIC_VIEWS);
        this.#spaceViews = known(saved.spaceViews, SPACE_VIEWS);
        this.groupBy = saved.groupBy ?? 'status';
        this.spaceGroupBy = saved.spaceGroupBy ?? 'topic';
        this.#filters = savedFilters(saved.filters);
        // Anything that isn't a page opens tasks.
        const page = saved.page;
        this.page = page && PAGES.includes(page) && (page !== 'space' || saved.space) ? page : 'tasks';
        if (this.page === 'space') this.space = saved.space ?? null;
        // Only the tasks page shows a topic.
        if (this.page !== 'tasks') this.topic = null;
        this.#settings = saved.settings && SETTINGS_SECTIONS.includes(saved.settings) ? saved.settings : null;
        this.subtasks = saved.subtasks ?? 'nested';
        this.panelWidth = saved.panelWidth ?? 560;
        this.unfolded = Array.isArray(saved.unfolded) ? saved.unfolded.filter((id) => typeof id === 'string') : [];
        if (saved.calendarView && CALENDAR_VIEWS.includes(saved.calendarView)) this.calendarView = saved.calendarView;
        if (typeof saved.calendarInbox === 'boolean') this.calendarInbox = saved.calendarInbox;
        if (typeof saved.calendarTracked === 'boolean') this.calendarTracked = saved.calendarTracked;
      }
    } catch {
      // Start fresh.
    }
  }

  save(): void {
    const saved: Saved = {
      topic: this.topic,
      layout: this.viewLayout,
      topicViews: this.#topicViews,
      spaceViews: this.#spaceViews,
      groupBy: this.groupBy,
      spaceGroupBy: this.spaceGroupBy,
      filters: this.#filters,
      page: this.page,
      settings: this.#settings,
      space: this.page === 'space' ? this.space : null,
      subtasks: this.subtasks,
      panelWidth: this.panelWidth,
      unfolded: this.unfolded,
      calendarView: this.calendarView,
      calendarInbox: this.calendarInbox,
      calendarTracked: this.calendarTracked,
    };
    this.storage?.setItem(KEY, JSON.stringify(saved));
  }

  /** Show a space's topics in the sidebar, or fold them away again. */
  unfold(spaceId: string, open: boolean): void {
    const rest = this.unfolded.filter((id) => id !== spaceId);
    this.unfolded = open ? [...rest, spaceId] : rest;
    this.save();
  }

  /** The day's plan (desktop; phones have it as a tab). */
  showToday(): void {
    this.#uncover();
    this.topic = null;
    this.page = 'today';
    this.tab = 'today';
    this.save();
  }

  /** Everything dated from today on, by day. */
  showUpcoming(): void {
    this.#uncover();
    this.topic = null;
    this.page = 'upcoming';
    this.save();
  }

  /** Planned and due tasks on an hour grid, a day, three days or a week at a time. */
  showCalendar(): void {
    this.#uncover();
    this.topic = null;
    this.page = 'calendar';
    this.tab = 'calendar';
    this.save();
  }

  /** The Inbox, with the filters it was left with. */
  showInbox(): void {
    this.#uncover();
    this.topic = null;
    this.page = 'tasks';
    this.tab = 'tasks';
    this.save();
  }

  showTopic(id: string): void {
    this.#uncover();
    if (this.page !== 'tasks' || this.topic !== id) this.#notes = false;
    this.topic = id;
    this.page = 'tasks';
    // A topic sits in Spaces, so that's the phone's tab for it.
    this.tab = 'spaces';
    this.save();
  }

  /** The quick-add box, starting as a note. */
  newNote(): void {
    this.addingNote = true;
    this.adding = '';
  }

  /** A short note in a toast; with `undo`, an Undo button for eight seconds. */
  say(text: string, undo?: () => void): void {
    toast(text, undo ? { action: { label: 'Undo', run: undo }, duration: 8000 } : {});
  }

  /** The archive: past work found by its words, archived and live alike. */
  showArchive(): void {
    this.#uncover();
    this.page = 'archive';
    this.topic = null;
    this.save();
  }

  /** What got done in a period, by space and topic. */
  showReview(): void {
    this.#uncover();
    this.page = 'review';
    this.topic = null;
    this.save();
  }

  showHabits(): void {
    this.#uncover();
    this.page = 'habits';
    this.tab = 'habits';
    this.topic = null;
    this.save();
  }

  /** The page of every space. */
  showSpaces(): void {
    this.#uncover();
    this.page = 'spaces';
    this.tab = 'spaces';
    this.topic = null;
    this.space = null;
    this.editingSpace = false;
    this.save();
  }

  /** The page that gives topics with no space one. */
  showSort(): void {
    this.#uncover();
    this.page = 'sort';
    this.tab = 'spaces';
    this.topic = null;
    this.space = null;
    this.save();
  }

  /** One space's own page. */
  showSpace(id: string): void {
    this.#uncover();
    if (this.page !== 'space' || this.space !== id) {
      this.editingSpace = false;
      this.#notes = false;
    }
    this.page = 'space';
    this.tab = 'spaces';
    this.topic = null;
    this.space = id;
    this.save();
  }

  /** New topic, habit or space from anywhere: opens its new-item dialog, a habit's on its page. */
  create(kind: 'topic' | 'habit' | 'space'): void {
    if (kind === 'topic') this.ask = { kind: 'new-topic', space: this.page === 'space' ? this.space : null };
    else if (kind === 'space') this.ask = { kind: 'new-space' };
    else {
      this.showHabits();
      this.creating = kind;
    }
  }
}
