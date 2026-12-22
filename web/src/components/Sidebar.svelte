<script lang="ts">
  import { Button, Icon, Menu, NavItem, NavSection, Sidebar, StatusDot, StatusIcon, Switcher, type DotState, type IconName } from 'mica';
  import '../lib/glyphs';
  import { MOD } from '../lib/keys';
  import { newMenu } from '../lib/palette';
  import { spaceItems, spaceMenuActions } from '../lib/spaces';
  import type { Screen } from '../lib/screen.svelte';
  import type { SpaceChoice } from '../lib/view';
  import { VIEW_NAMES, type ViewName } from '../lib/view';
  import InterestsNav from './InterestsNav.svelte';
  import RunningTimer from './RunningTimer.svelte';
  import WeekMeter from './WeekMeter.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const sync = $derived(screen.session.sync);
  const VIEWS: ViewName[] = ['all', 'inbox', 'in_progress', 'due_soon', 'agents'];
  /** Views whose count is work waiting on the person; the rest show none. */
  const WAITING: ViewName[] = ['inbox', 'due_soon', 'agents'];
  /** In progress uses the status's own icon; the rest draw from the icon set. */
  const VIEW_ICONS: Record<Exclude<ViewName, 'in_progress'>, IconName> = {
    all: 'list',
    inbox: 'inbox',
    due_soon: 'clock',
    agents: 'bot',
  };
  /** Habits still to do today. */
  const habitsLeft = $derived(
    [...screen.habitStats.values()].filter((s) => s.today.due && !s.today.done && !s.today.skipped).length,
  );
  const spaces = $derived(spaceItems(screen.spaces));
  const spaceActions = $derived(spaceMenuActions(ui));
  /** The spaces whose week shows: the one showing, or all of them added up under All. */
  const weekSpaces = $derived(
    screen.space === 'all' ? screen.spaces.map((s) => s.id) : screen.space ? [screen.space] : [],
  );
  const host = typeof location === 'undefined' ? 'slate' : location.host;

  const syncState = $derived(
    (
      {
        connecting: { state: 'busy', text: 'Connecting…' },
        online: { state: 'ok', text: `Synced to ${host}` },
        offline: { state: 'warn', text: 'Offline. Changes are kept here.' },
        'signed-out': { state: 'busy', text: 'Signing you in again…' },
        stopped: { state: 'warn', text: 'Reload to go on' },
      } satisfies Record<typeof sync.connection, { state: DotState; text: string }>
    )[sync.connection],
  );
</script>

<Sidebar label="Sidebar">
  {#snippet header()}
    <RunningTimer {screen} />
    <Switcher label="Switch space" heading="Spaces" items={spaces} value={screen.space ?? undefined} actions={spaceActions} labels={{ empty: screen.session.loaded ? 'No spaces yet' : 'Spaces' }} onchange={(s: SpaceChoice) => ui.showSpace(s)} />
    <div class="new">
      <Menu label="New" items={newMenu(ui)}>
        {#snippet trigger(props)}
          <Button {...props as object}>
            {#snippet icon()}<Icon name="plus" />{/snippet}
            New
          </Button>
        {/snippet}
      </Menu>
    </div>
  {/snippet}

  <NavSection label="Search">
    <NavItem label="Search or jump" hint={[MOD, 'K']} onclick={() => (ui.palette = true)}>
      {#snippet icon()}<Icon name="search" size="xl" />{/snippet}
    </NavItem>
  </NavSection>

  {#if weekSpaces.length}
    <NavSection title="This week">
      <div class="weeks">
        <WeekMeter {screen} spaceIds={weekSpaces} label={screen.space === 'all' ? 'All spaces' : screen.spaceName} />
      </div>
    </NavSection>
  {/if}

  <NavSection title="Views">
    <NavItem label="Today" active={ui.page === 'today'} onclick={() => ui.showToday()}>
      {#snippet icon(active)}<Icon name="today" size="xl" filled={active} />{/snippet}
    </NavItem>
    <NavItem label="Upcoming" active={ui.page === 'upcoming'} onclick={() => ui.showUpcoming()}>
      {#snippet icon(active)}<Icon name="calendar" size="xl" filled={active} />{/snippet}
    </NavItem>
    <NavItem label="Calendar" active={ui.page === 'calendar'} onclick={() => ui.showCalendar()}>
      {#snippet icon(active)}<Icon name="calendar-week" size="xl" filled={active} />{/snippet}
    </NavItem>
    {#each VIEWS as view (view)}
      <NavItem
        label={VIEW_NAMES[view]}
        active={!screen.project && ui.page === 'tasks' && ui.view === view}
        count={WAITING.includes(view) ? screen.counts[view] : undefined}
        onclick={() => ui.showView(view)}
      >
        {#snippet icon(active)}
          {#if view === 'in_progress'}
            <StatusIcon status="in_progress" label="" />
          {:else}
            <Icon name={VIEW_ICONS[view]} size="xl" filled={active} class={view === 'agents' && screen.counts.agents > 0 ? 'agents' : ''} />
          {/if}
        {/snippet}
      </NavItem>
    {/each}
    <NavItem label="Habits" active={ui.page === 'habits'} count={habitsLeft} onclick={() => ui.showHabits()}>
      {#snippet icon(active)}<Icon name="repeat" size="xl" filled={active} />{/snippet}
    </NavItem>
    <NavItem label="Review" active={ui.page === 'review'} onclick={() => ui.showReview()}>
      {#snippet icon(active)}<Icon name="chart" size="xl" filled={active} />{/snippet}
    </NavItem>
    <NavItem label="Archive" active={ui.page === 'archive'} onclick={() => ui.showArchive()}>
      {#snippet icon(active)}<Icon name="archive" size="xl" filled={active} />{/snippet}
    </NavItem>
  </NavSection>

  <InterestsNav {screen} />

  {#snippet footer()}
    <div class="foot">
      <StatusDot class="sync" size="sm" live state={syncState.state} label={syncState.text} />
      <Button variant="ghost" size="sm" label="Settings" onclick={() => (ui.settings = true)}>
        {#snippet icon()}<Icon name="settings" />{/snippet}
      </Button>
    </div>
  {/snippet}
</Sidebar>

<style>
  /* The agents view's bot takes the agent colour while it has changes to look at. */
  :global(.mica-icon.agents) {
    color: var(--agent);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .foot :global(.sync) {
    flex: 1;
    padding-left: var(--mica-space-4);
  }

  .weeks {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
    padding: 0 var(--mica-space-4);
  }

  .new {
    display: flex;
    flex-direction: column;
  }
</style>
