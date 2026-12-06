<script lang="ts">
  // The app window: sidebar on the left, the issue list beside it, and the
  // issue panel over the list when one is open. Phones get Phone instead.
  import { MediaQuery } from 'svelte/reactivity';
  import CommandPalette from './components/CommandPalette.svelte';
  import HabitPanel from './components/HabitPanel.svelte';
  import HabitsPage from './components/HabitsPage.svelte';
  import IssueList from './components/IssueList.svelte';
  import IssuePanel from './components/IssuePanel.svelte';
  import Phone from './components/Phone.svelte';
  import Picker from './components/Picker.svelte';
  import ProjectsPage from './components/ProjectsPage.svelte';
  import QuickAdd from './components/QuickAdd.svelte';
  import Settings from './components/Settings.svelte';
  import Sidebar from './components/Sidebar.svelte';
  import PriorityIcon from './components/icons/PriorityIcon.svelte';
  import StatusIcon from './components/icons/StatusIcon.svelte';
  import { moveCard, setPriority, setStatus } from './lib/actions';
  import { isTyping, moveSelection, plain } from './lib/keys';
  import { Screen } from './lib/screen.svelte';
  import { Session } from './lib/session.svelte';
  import { ISSUE_STATUSES, type IssueStatus, type Priority } from './lib/types';
  import { setUpOffline } from './lib/offline';
  import { Ui } from './lib/ui.svelte';
  import { PRIORITY_NAMES, PRIORITY_ORDER, STATUS_NAMES } from './lib/view';

  const session = new Session();
  const ui = new Ui();
  const screen = new Screen(session, ui);
  void session.open();
  // Only the built app gets the offline worker; dev serves files that change.
  if (import.meta.env.PROD) void setUpOffline(session.onlineOnly).catch(() => {});

  $effect(() => screen.tick());

  /** Phone-sized screens get the Today tabs instead of the sidebar window. */
  const phone = new MediaQuery('(max-width: 760px)');

  const openIssue = $derived(ui.open ? session.replica.issues.get(ui.open) : undefined);
  const openHabit = $derived.by(() => {
    const h = ui.habit ? session.replica.habits.get(ui.habit) : undefined;
    return h && !h.deleted ? h : undefined;
  });
  const selectedIssue = $derived(ui.selected ? session.replica.issues.get(ui.selected) : undefined);
  /** The issue S and P act on: the open one, else the selected row. */
  const target = $derived(openIssue ?? selectedIssue);
  let picking = $state<'status' | 'priority' | null>(null);

  // A link like /i/WRK-41 opens that issue once it has synced.
  let linked = $state(typeof location === 'undefined' ? null : (/^\/i\/([A-Z0-9-]+)$/.exec(location.pathname)?.[1] ?? null));
  $effect(() => {
    if (!linked) return;
    const found = screen.findByKey(linked);
    if (found) {
      ui.open = found.id;
      ui.selected = found.id;
      linked = null;
    } else if (session.sync.syncedAt) {
      linked = null;
    }
  });

  // Keep the address bar on the open issue, so a reload or a copied URL comes back to it.
  $effect(() => {
    if (linked) return;
    const path = openIssue && openIssue.number !== null ? `/i/${screen.key(openIssue)}` : '/';
    if (location.pathname !== path) history.replaceState(null, '', path);
  });

  // A deleted issue closes its panel.
  $effect(() => {
    if (ui.open && (!openIssue || openIssue.deleted)) ui.open = null;
  });

  // Keep the selected row in view as J and K move it.
  $effect(() => {
    const id = ui.selected;
    if (!id) return;
    document.querySelector(`[data-issue="${CSS.escape(id)}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  function onkeydown(e: KeyboardEvent) {
    // ⌘K (Ctrl+K off the Mac) works from anywhere, even while typing.
    if ((e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      ui.adding = null;
      ui.palette = !ui.palette;
      return;
    }
    if (isTyping(e) || !plain(e) || e.defaultPrevented || picking) return;
    if (ui.palette || ui.adding !== null || ui.settings || openHabit) return;
    const key = e.key;
    if (key === 'c' && !e.shiftKey) ui.adding = '';
    else if (e.shiftKey && ui.layout === 'board' && !ui.open && key.startsWith('Arrow')) {
      if (!moveSelectedCard(key)) return;
    } else if (key === 's' && target) picking = 'status';
    else if (key === 'p' && target) picking = 'priority';
    else if (ui.open) return; // The panel handles its own keys.
    else if (/^[1-9]$/.test(key)) {
      const n = Number(key) - 1;
      const space = screen.spaces[n];
      if (space) ui.showSpace(space.id);
      else if (n === screen.spaces.length) ui.showSpace('all');
      else return;
    } else if ((ui.page === 'projects' && !ui.project) || ui.page === 'habits') return; // The rest act on the issue list.
    else if (key === 'j' || key === 'ArrowDown' || key === 'k' || key === 'ArrowUp') {
      const step = key === 'j' || key === 'ArrowDown' ? 1 : -1;
      ui.selected = moveSelection(screen.order, ui.selected, step);
    } else if (key === 'l' || key === 'b') {
      ui.layout = key === 'l' ? 'list' : 'board';
      ui.save();
    } else if (key === 'Enter' && ui.selected) {
      ui.open = ui.selected;
    } else return;
    e.preventDefault();
  }

  /** Shift with an arrow moves the selected card: across columns or up and down its own. */
  function moveSelectedCard(key: string): boolean {
    const issue = selectedIssue;
    if (!issue) return false;
    const cols = screen.columns;
    const c = cols.findIndex((col) => col.issues.some((i) => i.id === issue.id));
    if (c === -1) return false;
    const col = cols[c]!;
    const at = col.issues.findIndex((i) => i.id === issue.id);
    if (key === 'ArrowLeft' || key === 'ArrowRight') {
      const next = cols[c + (key === 'ArrowLeft' ? -1 : 1)];
      if (!next) return true;
      moveCard(session.replica, next, issue, Math.min(at, next.issues.length));
    } else if (key === 'ArrowUp' || key === 'ArrowDown') {
      const to = at + (key === 'ArrowUp' ? -1 : 1);
      if (to < 0 || to >= col.issues.length) return true;
      moveCard(session.replica, col, issue, to);
    } else return false;
    return true;
  }

  const STATUS_OPTIONS = ISSUE_STATUSES.map((s) => ({ value: s, label: STATUS_NAMES[s] }));
  const PRIORITY_OPTIONS = PRIORITY_ORDER.map((p) => ({ value: p, label: PRIORITY_NAMES[p] }));
</script>

<svelte:window {onkeydown} />

{#if phone.current}
  <Phone {screen} open={openIssue} />
{:else}
  <div class="shell">
    <Sidebar {screen} />
    <div class="main">
      {#if ui.page === 'projects' && !ui.project}
        <ProjectsPage {screen} />
      {:else if ui.page === 'habits'}
        <HabitsPage {screen} />
      {:else}
        <IssueList {screen} />
      {/if}
      {#if openIssue && !openIssue.deleted}
        <IssuePanel {screen} issue={openIssue} />
      {:else if ui.page === 'habits' && openHabit}
        <HabitPanel {screen} habit={openHabit} />
      {/if}
    </div>
  </div>
{/if}

{#if picking === 'status' && target}
  <Picker
    title="Status"
    options={STATUS_OPTIONS}
    current={target.status}
    onpick={(s: IssueStatus) => setStatus(session.replica, target, s)}
    onclose={() => (picking = null)}
  >
    {#snippet icon(s: IssueStatus)}<StatusIcon status={s} />{/snippet}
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
{/if}

{#if ui.palette}
  <CommandPalette {screen} />
{:else if ui.adding !== null}
  <QuickAdd {screen} />
{:else if ui.settings}
  <Settings {screen} />
{/if}

{#if ui.toast || session.problems.length}
  <div class="toasts">
    {#each session.problems as problem, i (i)}
      <div class="toast glass problem" role="alert">
        {problem}
        <button type="button" onclick={() => (session.problems = session.problems.filter((_, j) => j !== i))}>
          Dismiss
        </button>
      </div>
    {/each}
    {#if ui.toast}
      <div class="toast glass" role="status">
        {ui.toast.text}
        {#if ui.toast.undo}
          <button
            type="button"
            onclick={() => {
              ui.toast?.undo?.();
              ui.toast = null;
            }}>Undo</button
          >
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  /* slate fills the whole window, like a native app: no frame around it. */
  .shell {
    position: fixed;
    inset: 0;
    overflow: hidden;
    display: flex;
  }

  .main {
    flex: 1;
    min-width: 0;
    display: flex;
    position: relative;
    background: var(--mica-raised);
    /* Keep clear of the notch, status bar and home bar on iPad and iPhone. */
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) 0;
  }

  .toasts {
    position: fixed;
    left: 50%;
    bottom: calc(16px + env(safe-area-inset-bottom));
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 30;
  }

  .toast {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 14px;
    border-radius: var(--mica-radius-xl);
    font-size: var(--mica-font-size-sm);
    max-width: 420px;
  }

  .toast.problem {
    color: var(--urgent);
  }

  .toast button {
    color: var(--mica-accent);
    font-weight: 500;
    white-space: nowrap;
  }
</style>
