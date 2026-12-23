<script lang="ts">
  // The app window: sidebar on the left and the page beside it. A task
  // opens over the whole page, or (his setting) in the side bar: beside the
  // list on wide screens, over it on narrower ones, as a habit does.
  // Phones get Phone instead.
  import { Icon, Panel, PriorityIcon, SplitView, StatusIcon, Toaster, breakpoints, pageTransition } from 'mica';
  import { untrack } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import ArchivePage from './components/ArchivePage.svelte';
  import ReviewPage from './components/ReviewPage.svelte';
  import CommandPalette from './components/CommandPalette.svelte';
  import HabitPanel from './components/HabitPanel.svelte';
  import HabitsPage from './components/HabitsPage.svelte';
  import HoursDialog from './components/HoursDialog.svelte';
  import AreasPage from './components/AreasPage.svelte';
  import InterestPage from './components/InterestPage.svelte';
  import TaskList from './components/TaskList.svelte';
  import TaskPage from './components/TaskPage.svelte';
  import TaskPanel from './components/TaskPanel.svelte';
  import Phone from './components/Phone.svelte';
  import Picker from './components/Picker.svelte';
  import TodayPage from './components/TodayPage.svelte';
  import CalendarPage from './components/CalendarPage.svelte';
  import UpcomingPage from './components/UpcomingPage.svelte';
  import QuickAdd from './components/QuickAdd.svelte';
  import Settings from './components/Settings.svelte';
  import SpaceDialog from './components/SpaceDialog.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import SortPage from './components/SortPage.svelte';
  import TopicDialogs from './components/TopicDialogs.svelte';
  import { moveCard, setPriority, setStatus } from './lib/actions';
  import { canvasId, cardsOn } from './lib/canvas';
  import { Chord, isTyping, moveSelection, plain } from './lib/keys';
  import { Screen } from './lib/screen.svelte';
  import { Session } from './lib/session.svelte';
  import { openInOf, settingsOf, themeColorOf } from './lib/settings';
  import { TASK_STATUSES, type Task, type TaskStatus, type Priority } from './lib/types';
  import { Activity, IdleNudge } from './lib/idle';
  import { currentChoice, moveTask, projectChoices, spaceChoices, type Place } from './lib/move';
  import { setUpOffline } from './lib/offline';
  import { Levels, type Past } from './lib/past';
  import { toggleArchive } from './lib/put-away';
  import { toggleTimer } from './lib/time';
  import { showProblems, showReload } from './lib/problems.svelte';
  import { keepTheme, showTheme } from './lib/theme';
  import { Ui } from './lib/ui.svelte';
  import { PRIORITY_NAMES, PRIORITY_ORDER, STATUS_NAMES } from './lib/view';

  // Tests pass their own session and ui; the app makes its own. Both are
  // fixed for the app's life, so they're read once.
  const props: { session?: Session; ui?: Ui; past?: Past } = $props();
  const session = untrack(() => props.session) ?? new Session();
  const ui = untrack(() => props.ui) ?? new Ui();
  const levels = new Levels(untrack(() => props.past) ?? window.history);
  const screen = new Screen(session, ui);
  void session.open();
  showProblems(session);
  showReload(session);
  // Only the built app gets the offline worker; dev serves files that change.
  if (import.meta.env.PROD) void setUpOffline(session.onlineOnly).catch(() => {});

  $effect(() => screen.tick());

  // A timer left running for an hour with nothing happening gets a nudge:
  // checked each minute, and on coming back to the app.
  const activity = new Activity(localStorage);
  const idle = new IdleNudge(session.replica, activity, (id) => {
    const task = session.replica.tasks.get(id);
    return task ? screen.key(task) : 'that task';
  });
  $effect(() => {
    void screen.now;
    void screen.timers;
    untrack(() => idle.check(Date.now()));
  });
  function onvisibilitychange() {
    if (document.visibilityState === 'visible') idle.check(Date.now());
  }

  /** Phone-sized screens (below mica's sm) get the Today tabs instead of the sidebar window. */
  const phone = new MediaQuery(`(width < ${breakpoints.sm}px)`);

  /** The theme from Settings, once it's here (or can't come, offline): until then the page keeps the one it started in. */
  const usual = $derived(
    settingsOf(session.replica).theme_color || session.sync.syncedAt || session.sync.connection === 'offline' ? themeColorOf(session.replica) : null,
  );
  /** The whole app is in the color of the area or topic that's open. A phone's other tabs leave that page behind. */
  const theme = $derived((phone.current && ui.tab !== 'interests' ? undefined : screen.openTheme) ?? usual);
  // Before the page changes, so its first frame is in the new color.
  $effect.pre(() => {
    if (theme) showTheme(theme);
  });
  // A computer opens again on the page he left, a phone on Today.
  const next = $derived(phone.current ? usual : theme);
  $effect(() => {
    if (next) keepTheme(next);
  });

  /** Whether an open panel sits beside the list rather than over it, as mica's SplitView says. */
  let docked = $state(false);

  const openTask = $derived(ui.open ? session.replica.tasks.get(ui.open) : undefined);
  const openHabit = $derived.by(() => {
    const h = ui.habit ? session.replica.habits.get(ui.habit) : undefined;
    return h && !h.deleted ? h : undefined;
  });
  const openInterest = $derived.by(() => {
    const i = ui.interest ? session.replica.interests.get(ui.interest) : undefined;
    return i && !i.deleted ? i : undefined;
  });
  /** The open task shows over the whole page: always on a phone, elsewhere unless he picked the side bar. */
  const covered = $derived(!!openTask && !openTask.deleted && (phone.current || openInOf(session.replica) === 'page'));
  /** The page is out of sight and reach, under a task or Settings. */
  const hidden = $derived(covered || ui.settings !== null);
  $effect.pre(() => {
    ui.covered = covered;
  });

  /** The tasks on the page the open one came from, as they were then: next and previous go through them. */
  let around = $state.raw<string[]>([]);
  const near = $derived(
    around.filter((id) => {
      const t = session.replica.tasks.get(id);
      return t && !t.deleted;
    }),
  );
  /** Where the open task is among them; null for one that isn't, like a subtask opened from its parent. */
  const place = $derived.by(() => {
    const at = covered && ui.depth === 1 ? near.indexOf(ui.open!) : -1;
    return at === -1 ? null : { at: at + 1, of: near.length };
  });

  /** The tasks showing on the page, in reading order. */
  function showing(): string[] {
    const home = onCanvas() ? screen.project?.id : ui.page === 'interest' && ui.pageTab === 'canvas' ? openInterest?.id : undefined;
    // A canvas only draws the cards in view, so it's asked for all of them.
    if (home) return cardsOn(session.replica, canvasId(home)).map((c) => c.task.id);
    const rows = document.querySelectorAll<HTMLElement>('.page [data-task]');
    return [...new Set([...rows].map((row) => row.dataset.task!))];
  }

  function step(by: 1 | -1) {
    const to = place ? near[place.at - 1 + by] : undefined;
    if (to) ui.step(to, by);
  }

  /** What shows a task on the page: its row, or its card on a board or a canvas. */
  function shownAs(id: string): HTMLElement | undefined {
    const at = CSS.escape(id);
    const el = document.querySelector<HTMLElement>(`[data-task="${at}"], .mica-canvas-item[data-id="${at}"]`);
    // A card partly off the canvas stays out of it: bringing it into view would move the canvas.
    const canvas = el?.closest('.mica-canvas-surface');
    if (!el || !canvas) return el ?? undefined;
    const [card, all] = [el.getBoundingClientRect(), canvas.getBoundingClientRect()];
    return card.left >= all.left && card.right <= all.right && card.top >= all.top && card.bottom <= all.bottom ? el : undefined;
  }

  // A task that takes the whole page moves as Material's pages do: a row
  // slides in, a card grows into its page, and neighbors slide sideways.
  // The side bar has mica's own motion.
  ui.move = (how, id, change) =>
    untrack(() => {
      if (!phone.current && openInOf(session.replica) === 'side') return change();
      const item = () => shownAs(id);
      const level = ui.depth === (how === 'in' ? 0 : 1);
      const grows = level && !!item()?.matches('.mica-board-card, .mica-canvas-item');
      const kind = how === 'in' ? (grows ? 'expand' : 'forward') : how === 'out' ? (grows ? 'collapse' : 'backward') : how;
      void pageTransition(kind, change, level && how !== 'next' && how !== 'previous' ? { item } : {});
    });

  // Back from a page, the keyboard is where it was: on what opened the
  // task, or on the row of the one he stepped to.
  let from: { el: Element | null; first: string; last: string } | null = null;
  $effect.pre(() => {
    if (!covered || ui.depth !== 1) return;
    const id = ui.open!;
    untrack(() => {
      if (from) from.last = id;
      else {
        from = { el: document.activeElement, first: id, last: id };
        around = showing();
      }
    });
  });
  $effect(() => {
    if (covered || !from) return;
    const { first, last: id } = from;
    const el = first === id ? from.el : null;
    from = null;
    // Focus he has already put elsewhere, like the sidebar, stays there.
    if (document.activeElement && document.activeElement !== document.body) return;
    // Its row may be gone, as when he archived it: then the next one there, or the one before.
    const at = near.indexOf(id);
    const row = [id, ...near.slice(at + 1), ...near.slice(0, Math.max(at, 0)).reverse()]
      .map((t) => document.querySelector(`[data-task="${CSS.escape(t)}"]`))
      .find((r) => r !== null);
    const to = el?.isConnected && el !== document.body ? el : (row?.querySelector('.open') ?? row);
    (to as HTMLElement | null | undefined)?.focus({ preventScroll: true });
  });

  const selectedTask = $derived(ui.selected ? session.replica.tasks.get(ui.selected) : undefined);
  /** The task S, P, M, T and E act on: the open one, else the row selected on this page; none under Settings. */
  const target = $derived(
    ui.settings ? undefined : (openTask ?? (ui.selectedHere ? session.replica.tasks.get(ui.selectedHere) : undefined)),
  );
  let picking = $state<'status' | 'priority' | null>(null);

  // A link like /t/WRK-41 opens that task once it has synced.
  const keyInPath = () => (typeof location === 'undefined' ? null : (/^\/t\/([A-Z0-9-]+)$/.exec(location.pathname)?.[1] ?? null));
  let linked = $state(keyInPath());
  $effect(() => {
    if (!linked) return;
    const found = screen.findByKey(linked);
    if (found) {
      ui.show(found.id);
      ui.selected = found.id;
      linked = null;
    } else if (session.sync.syncedAt) {
      // Not a task here: maybe the old id of one that moved to another space.
      const key = linked;
      linked = null;
      void session.findTask(key).then((id) => {
        if (id && !ui.open) {
          ui.show(id);
          ui.selected = id;
        }
      });
    }
  });

  /** The open task's address, or the app's. */
  function path(): string {
    return !ui.settings && openTask && openTask.number !== null ? `/t/${screen.key(openTask)}` : '/';
  }

  /** What is open over the page: each task he went into, and Settings. The browser's history has an entry for each. */
  const depth = $derived((covered ? ui.depth : 0) + (ui.settings ? 1 : 0));

  // Keep the address bar on the open task, so a reload or a copied URL comes back to it.
  $effect(() => {
    if (linked) return;
    const to = path();
    const want = depth;
    untrack(() => levels.sync(want, to));
  });

  /** The browser's Back or Forward, or a phone's swipe. */
  function onpopstate() {
    if (linked) return;
    const out = levels.popped(depth);
    // Forward again, to a task he had come back from.
    const key = out < 0 ? keyInPath() : null;
    const found = key ? screen.findByKey(key) : undefined;
    // The effect above settles the history once either has changed.
    if (out > 0) {
      const tasks = ui.settings ? out - 1 : out;
      ui.settings = null;
      if (tasks) ui.back(undefined, tasks);
    } else if (found) ui.open = found.id;
    else levels.sync(depth, path());
  }

  // A deleted task closes its panel.
  $effect(() => {
    if (ui.open && (!openTask || openTask.deleted)) ui.show(null);
  });

  // Keep the selected row in view as J and K move it.
  $effect(() => {
    const id = ui.selected;
    if (!id) return;
    document.querySelector(`[data-task="${CSS.escape(id)}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  /** N then T makes a topic, N then H a habit, N then A an area. */
  const newChord = new Chord('n', ['n', 't', 'h', 'a']);

  /** Whether a project's canvas shows (an interest page leaves every key to its own page). */
  function onCanvas(): boolean {
    return ui.layout === 'canvas' && screen.project !== null && ui.pageTab !== 'notes';
  }

  /**
   * Whether the page shows the task list (or board, or a project's canvas)
   * that J, K and Enter act on. Every other page, and a project's
   * notes, leaves those keys alone, so they never move or open a hidden row.
   */
  function onTaskList(): boolean {
    if (ui.page !== 'tasks') return false;
    return !(screen.project && ui.pageTab === 'notes');
  }

  function onkeydown(e: KeyboardEvent) {
    activity.touch(Date.now());
    // ⌘K (Ctrl+K off the Mac) works from anywhere, even while typing.
    if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      ui.adding = null;
      ui.palette = !ui.palette;
      return;
    }
    if (isTyping(e) || !plain(e) || e.defaultPrevented || picking || ui.moving) return;
    if (ui.palette || ui.adding !== null || ui.hours || ui.newSpace || ui.renameSpace || ui.editingInterest) return;
    if (ui.settings && e.key === 'Escape') {
      ui.settings = null;
      e.preventDefault();
      return;
    }
    if (covered && !ui.settings && e.key === 'Escape') {
      ui.back();
      e.preventDefault();
      return;
    }
    if (covered && !ui.settings && (e.key === 'j' || e.key === 'k')) {
      step(e.key === 'j' ? 1 : -1);
      e.preventDefault();
      return;
    }
    // Beside the list, the panel leaves keys pressed outside it
    // to the list: J and K move through tasks and the panel follows.
    const beside = docked && !hidden && !phone.current && !(e.target as Element | null)?.closest?.('.mica-side-panel');
    const sidePanel = hidden ? undefined : openHabit;
    if (sidePanel && !beside) return;
    if (beside && e.key === 'Escape' && (ui.open || sidePanel)) {
      ui.open = null;
      ui.habit = null;
      e.preventDefault();
      return;
    }
    const key = e.key;
    const chord = e.shiftKey ? null : newChord.press(key, Date.now());
    if (chord === 'start') {
      e.preventDefault();
      return;
    }
    if (chord === 'n') ui.newNote();
    else if (chord) ui.create(chord === 't' ? 'project' : chord === 'h' ? 'habit' : 'interest');
    else if (key === 'c' && !e.shiftKey) ui.adding = '';
    else if (ui.settings) return; // The rest act on the page behind it.
    else if (e.shiftKey && ui.layout === 'board' && !ui.open && key.startsWith('Arrow')) {
      if (!moveSelectedCard(key)) return;
    } else if (key === 's' && target) picking = 'status';
    else if (key === 'p' && target) picking = 'priority';
    else if (key === 'm' && target) ui.moving = 'project';
    else if ((key === 't' || key === 'T') && target) toggleTimer(session.replica, target.id, session.replica.clock.now(), e.shiftKey);
    else if (key === 'e' && target) archiveTarget(target);
    else if (ui.open && !beside) return; // The panel or the page handles its own keys.
    else if (/^[1-9]$/.test(key)) {
      const n = Number(key) - 1;
      const space = screen.spaces[n];
      if (space) ui.showSpace(space.id);
      else if (n === screen.spaces.length) ui.showSpace('all');
      else return;
    } else if (key === 'v' && ui.page === 'interest' && openInterest) ui.pageTab = 'canvas';
    // A topic's notes are one of its views, so these leave them for another.
    else if (ui.page === 'tasks' && (key === 'l' || key === 'b' || (key === 'v' && screen.project))) {
      ui.pageTab = 'tasks';
      ui.layout = key === 'l' ? 'list' : key === 'b' ? 'board' : 'canvas';
      ui.save();
    } else if (!onTaskList()) return; // The rest act on the task list.
    // The canvas moves and opens its own cards with the arrows and Enter.
    else if (onCanvas() && (key.startsWith('Arrow') || key === 'Enter' || key === 'j' || key === 'k')) return;
    else if (key === 'j' || key === 'ArrowDown' || key === 'k' || key === 'ArrowUp') {
      const step = key === 'j' || key === 'ArrowDown' ? 1 : -1;
      ui.selected = moveSelection(screen.order, ui.selected, step);
      if (ui.open && ui.selected) ui.step(ui.selected);
    } else if (key === 'Enter' && ui.selected) {
      ui.open = ui.selected;
    } else return;
    e.preventDefault();
  }

  /** E archives the open task, or the selected row and moves on to the next one, to go down a list. */
  function archiveTarget(task: Task) {
    const rows = ui.open ? [] : showing();
    const at = rows.indexOf(task.id);
    const gone = (id: string) => id === task.id || session.replica.tasks.get(id)?.parent_id === task.id;
    const leaving = task.archived_at == null;
    toggleArchive(screen, task);
    if (!leaving || at === -1) return;
    ui.selected = rows.slice(at).find((id) => !gone(id)) ?? rows.slice(0, at).reverse().find((id) => !gone(id)) ?? null;
  }

  /** Shift with an arrow moves the selected card: across columns or up and down its own. */
  function moveSelectedCard(key: string): boolean {
    const task = selectedTask;
    if (!task) return false;
    const cols = screen.columns;
    const c = cols.findIndex((col) => col.tasks.some((i) => i.id === task.id));
    if (c === -1) return false;
    const col = cols[c]!;
    const at = col.tasks.findIndex((i) => i.id === task.id);
    if (key === 'ArrowLeft' || key === 'ArrowRight') {
      const next = cols[c + (key === 'ArrowLeft' ? -1 : 1)];
      if (!next) return true;
      moveCard(session.replica, next, task, Math.min(at, next.tasks.length));
    } else if (key === 'ArrowUp' || key === 'ArrowDown') {
      const to = at + (key === 'ArrowUp' ? -1 : 1);
      if (to < 0 || to >= col.tasks.length) return true;
      moveCard(session.replica, col, task, to);
    } else return false;
    return true;
  }

  const STATUS_OPTIONS = TASK_STATUSES.map((s) => ({ value: s, label: STATUS_NAMES[s] }));
  const PRIORITY_OPTIONS = PRIORITY_ORDER.map((p) => ({ value: p, label: PRIORITY_NAMES[p] }));
</script>

<svelte:window {onkeydown} {onpopstate} onpointerdowncapture={() => activity.touch(Date.now())} />
<svelte:document {onvisibilitychange} />

{#if phone.current}
  <Phone {screen} open={openTask} {place} onstep={step} />
{:else}
  <div class="shell mica-frame">
    <Sidebar {screen} />
    <SplitView bind:docked bind:width={() => ui.panelWidth, (w) => ((ui.panelWidth = w), ui.save())} minWidth={420} maxWidth={960}>
      <Panel element="div" padded={false} label="Page" class="page">
        <div class="stage">
          <!-- Still there under an open task or Settings, so its scroll place and a canvas's view are kept. -->
          <div class="main" class:under={hidden} inert={hidden} data-mica-page={hidden ? undefined : ''}>
            {#if ui.page === 'today'}
              <TodayPage {screen} week={false} />
            {:else if ui.page === 'upcoming'}
              <UpcomingPage {screen} />
            {:else if ui.page === 'calendar'}
              <CalendarPage {screen} />
            {:else if ui.page === 'habits'}
              <HabitsPage {screen} />
            {:else if ui.page === 'interest' && openInterest}
              <InterestPage {screen} interest={openInterest} />
            {:else if ui.page === 'interests' || ui.page === 'interest'}
              <AreasPage {screen} />
            {:else if ui.page === 'sort'}
              <SortPage {screen} />
            {:else if ui.page === 'archive'}
              <ArchivePage {screen} />
            {:else if ui.page === 'review'}
              <ReviewPage {screen} />
            {:else}
              <TaskList {screen} />
            {/if}
          </div>
          {#if covered && openTask}
            <div class="task" class:under={ui.settings} inert={ui.settings !== null}>
              <TaskPage {screen} task={openTask} {place} onstep={step} />
            </div>
          {/if}
          {#if ui.settings}<Settings {screen} />{/if}
        </div>
      </Panel>
      {#snippet panel()}
        {#if openTask && !openTask.deleted && !hidden}
          <TaskPanel {screen} task={openTask} />
        {:else if ui.page === 'habits' && openHabit && !hidden}
          <HabitPanel {screen} habit={openHabit} />
        {/if}
      {/snippet}
    </SplitView>
  </div>
{/if}

{#if picking === 'status' && target}
  <Picker
    title="Status"
    options={STATUS_OPTIONS}
    current={target.status}
    onpick={(s: TaskStatus) => setStatus(session.replica, target, s)}
    onclose={() => (picking = null)}
  >
    {#snippet icon(s: TaskStatus)}<StatusIcon status={s} />{/snippet}
  </Picker>
{:else if picking === 'priority' && target}
  <Picker
    title="Priority"
    options={PRIORITY_OPTIONS}
    current={target.priority}
    onpick={(p: Priority) => setPriority(session.replica, target, p)}
    onclose={() => (picking = null)}
  >
    {#snippet icon(p: Priority)}<PriorityIcon priority={p} />{/snippet}
  </Picker>
{:else if ui.moving && target}
  {@const choices = ui.moving === 'space' ? spaceChoices(session.replica, target) : projectChoices(session.replica, target)}
  <Picker
    title={ui.moving === 'space' ? `Move ${screen.key(target)} to space` : `Move ${screen.key(target)} to topic`}
    options={choices}
    current={currentChoice(choices, target)}
    onpick={(to: Place) => {
      const note = moveTask(session.replica, target, to);
      if (note) ui.say(note);
    }}
    onclose={() => (ui.moving = null)}
  >
    {#snippet icon(to: Place)}<Icon name={ui.moving === 'space' ? 'layers' : to.project ? 'projects' : 'minus'} size="lg" />{/snippet}
  </Picker>
{/if}

{#if ui.palette}
  <CommandPalette {screen} />
{:else if ui.adding !== null}
  <QuickAdd {screen} />
{:else if ui.hours}
  <HoursDialog {screen} spaceId={ui.hours} />
{:else if ui.newSpace || ui.renameSpace}
  <SpaceDialog {screen} spaceId={ui.renameSpace} />
{:else if ui.ask}
  {#key ui.ask}<TopicDialogs {screen} ask={ui.ask} />{/key}
{/if}

<!-- On a phone, clear of the tab bar and the running timer above it. -->
<Toaster />

<style>
  /* slate fills the whole window, like a native app. mica's .mica-frame sets
     the sidebar on its ground, the page in as a rounded panel and an open
     task beside it as another. */
  .shell {
    position: fixed;
    inset: 0;
    overflow: hidden;
    /* Hidden still scrolls when something inside takes focus or is
       scrolled into view, which shifted the whole app up and left a gray
       band under it. Clip can't scroll at all. */
    overflow: clip;
  }

  .shell :global(.page) {
    flex: 1;
  }

  .stage {
    position: relative;
    height: 100%;
  }

  /* Hidden but still laid out, which is what keeps its place. */
  .under {
    visibility: hidden;
  }

  /* Out of the layout, so the task still fills the stage. */
  .task {
    display: contents;
  }

  .main {
    height: 100%;
    min-width: 0;
    display: flex;
    position: relative;
    /* Keep clear of the notch, status bar and home bar on iPad and iPhone. */
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) 0;
  }
</style>
