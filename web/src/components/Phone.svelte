<script lang="ts">
  // The app on an iPhone: Today, Calendar, Inbox, Habits and Spaces tabs at the
  // bottom (topics open from Spaces) with the same New menu as the sidebar, and search and
  // Settings at the top. No board: dragging cards on a phone is fiddly, and the list
  // does the same work. An open task covers the whole screen, and so does Settings.
  import { Button, Icon, Menu, Panel, TabBar, type IconName, type Tab as BarTab } from 'mica';
  import '../lib/glyphs';
  import { newMenu } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import type { Tab } from '../lib/ui.svelte';
  import HabitPanel from './HabitPanel.svelte';
  import CalendarPage from './CalendarPage.svelte';
  import HabitsPage from './HabitsPage.svelte';
  import SpacesPage from './SpacesPage.svelte';
  import SortPage from './SortPage.svelte';
  import SpacePage from './SpacePage.svelte';
  import TaskList from './TaskList.svelte';
  import TaskPage, { type Place } from './TaskPage.svelte';
  import ArchivePage from './ArchivePage.svelte';
  import ReviewPage from './ReviewPage.svelte';
  import NotesPage from './NotesPage.svelte';
  import Settings from './Settings.svelte';
  import TodayPage from './TodayPage.svelte';

  let {
    screen,
    open,
    place = null,
    onstep = () => {},
  }: { screen: Screen; open: Task | undefined; place?: Place | null; onstep?: (by: 1 | -1) => void } = $props();
  const ui = $derived(screen.ui);
  const covered = $derived(!!open && !open.deleted);
  /** The page and its tabs are out of sight and reach, under a task or Settings. */
  const hidden = $derived(covered || ui.settings !== null);
  const habit = $derived.by(() => {
    const h = ui.habit ? screen.session.replica.habits.get(ui.habit) : undefined;
    return h && !h.deleted ? h : undefined;
  });
  const space = $derived.by(() => {
    const i = ui.space ? screen.session.replica.spaces.get(ui.space) : undefined;
    return i && !i.deleted ? i : undefined;
  });

  const TABS: BarTab<Tab>[] = [
    { value: 'today', label: 'Today' },
    { value: 'calendar', label: 'Calendar' },
    { value: 'tasks', label: 'Inbox' },
    { value: 'habits', label: 'Habits' },
    { value: 'spaces', label: 'Spaces' },
  ];
  const TAB_ICONS: Record<Tab, IconName> = { today: 'today', calendar: 'calendar-week', tasks: 'inbox', habits: 'repeat', spaces: 'compass' };

  function show(tab: Tab) {
    if (tab === 'spaces') ui.showSpaces();
    else if (tab === 'calendar') ui.showCalendar();
    else if (tab === 'habits') ui.showHabits();
    else if (tab === 'tasks') ui.showInbox();
    else {
      // Today from the Archive or Review, which no tab leads to, leaves it.
      if (ui.page === 'archive' || ui.page === 'review' || ui.page === 'notes') ui.page = 'tasks';
      ui.tab = tab;
    }
  }
</script>

<div class="phone mica-frame">
  <Panel element="div" padded={false} label="Page" class={["page", hidden && "covered"]} inert={hidden} data-mica-page={hidden ? undefined : ''}>
    <div class="screen">
      <div class="top">
        <Button variant="ghost" size="lg" label="Search" onclick={() => (ui.palette = true)}>
          {#snippet icon()}
            <Icon name="search" />
          {/snippet}
        </Button>
        <Button variant="ghost" size="lg" label="Settings" onclick={() => (ui.settings = 'spaces')}>
          {#snippet icon()}
            <Icon name="settings" />
          {/snippet}
        </Button>
      </div>

      <div class="body">
        {#if ui.page === 'archive'}
          <div class="stack">
            <div class="back">
              <Button variant="ghost" size="sm" onclick={() => ui.showInbox()}>
                {#snippet icon()}<Icon name="chevron-left" />{/snippet}
                Inbox
              </Button>
            </div>
            <ArchivePage {screen} phone />
          </div>
        {:else if ui.page === 'review'}
          <div class="stack">
            <div class="back">
              <Button variant="ghost" size="sm" onclick={() => ui.showInbox()}>
                {#snippet icon()}<Icon name="chevron-left" />{/snippet}
                Inbox
              </Button>
            </div>
            <ReviewPage {screen} phone />
          </div>
        {:else if ui.page === 'notes'}
          <div class="stack">
            <div class="back">
              <Button variant="ghost" size="sm" onclick={() => ui.showInbox()}>
                {#snippet icon()}<Icon name="chevron-left" />{/snippet}
                Inbox
              </Button>
            </div>
            <NotesPage {screen} phone />
          </div>
        {:else if ui.tab === 'today'}
          <TodayPage {screen} phone />
        {:else if ui.tab === 'calendar'}
          <CalendarPage {screen} phone />
        {:else if ui.tab === 'spaces' && ui.topic}
          <TaskList {screen} phone />
        {:else if ui.tab === 'spaces' && ui.page === 'space' && space}
          <SpacePage {screen} {space} phone />
        {:else if ui.tab === 'spaces' && ui.page === 'sort'}
          <SortPage {screen} phone />
        {:else if ui.tab === 'spaces'}
          <SpacesPage {screen} phone />
        {:else if ui.tab === 'habits'}
          <HabitsPage {screen} phone />
        {:else}
          <TaskList {screen} phone />
        {/if}
        {#if habit && !covered}
          <HabitPanel {screen} {habit} />
        {/if}
      </div>
    </div>
  </Panel>

  <TabBar tabs={TABS} value={ui.page === 'archive' || ui.page === 'review' || ui.page === 'notes' ? undefined : ui.tab} onchange={show} label="Tabs" class={[hidden && "covered"]} inert={hidden}>
    {#snippet icon(tab, selected)}
      <Icon name={TAB_ICONS[tab.value]} size="xl" filled={selected} />
    {/snippet}
    {#snippet action()}
      {#if !open && !habit && !(space && ui.tab === 'spaces')}
        <Menu label="New" align="end" items={newMenu(ui)}>
          {#snippet trigger(props)}
            <Button {...props as object} variant="primary" size="lg" label="New">
              {#snippet icon()}
                <Icon name="plus" />
              {/snippet}
            </Button>
          {/snippet}
        </Menu>
      {/if}
    {/snippet}
  </TabBar>

  {#if open && covered}
    <div class={['cover', ui.settings && 'covered']} inert={ui.settings !== null}><TaskPage {screen} task={open} {place} {onstep} phone /></div>
  {/if}
  {#if ui.settings}
    <div class="cover"><Settings {screen} phone /></div>
  {/if}
</div>

<style>
  /* mica's frame stacks the page over the tab bar, which sits on the frame
     clear of the home indicator. */
  .phone {
    position: fixed;
    inset: 0;
  }

  .phone :global(.page) {
    flex: 1;
  }

  /* Hidden under an open task or Settings but still laid out, which keeps the scroll place.
     Not called under: mica's page header takes that class once its page scrolls. */
  .phone :global(.covered) {
    visibility: hidden;
  }

  .cover {
    position: absolute;
    inset: 0;
    background: var(--mica-panel);
  }

  .screen {
    height: 100%;
    display: flex;
    flex-direction: column;
    padding-top: env(safe-area-inset-top);
  }

  .top {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: var(--mica-space-2);
    padding: var(--mica-space-2) var(--mica-space-3);
  }

  /* A back link above its page: the body lays pages out in a row. */
  .stack {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .back {
    padding: var(--mica-space-2) var(--mica-space-3) 0;
  }

  /* The page fades out over its last stretch above the tab bar, so each
     page pads its scroller by --page-end to let the last row scroll clear. */
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    position: relative;
    --page-end: var(--mica-frame-fade);
  }
</style>
