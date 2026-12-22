<script lang="ts">
  import { Button, Icon, Menu, NavItem, NavSection, Sidebar, StatusDot, Switcher, type DotState } from 'mica';
  import '../lib/glyphs';
  import { newMenu } from '../lib/palette';
  import { spaceItems, spaceMenuActions } from '../lib/spaces';
  import type { Screen } from '../lib/screen.svelte';
  import type { SpaceChoice } from '../lib/view';
  import InterestsNav from './InterestsNav.svelte';
  import RunningTimer from './RunningTimer.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const sync = $derived(screen.session.sync);
  /** Habits still to do today. */
  const habitsLeft = $derived(
    [...screen.habitStats.values()].filter((s) => s.today.due && !s.today.done && !s.today.skipped).length,
  );
  const spaces = $derived(spaceItems(screen.spaces));
  const spaceActions = $derived(spaceMenuActions(ui));
  const syncState = $derived(
    (
      {
        connecting: { state: 'busy', text: 'Connecting…' },
        online: { state: 'ok', text: 'Synced' },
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
      <Button variant="ghost" label="Search" onclick={() => (ui.palette = true)}>
        {#snippet icon()}<Icon name="search" />{/snippet}
      </Button>
    </div>
  {/snippet}

  <NavSection title="Plan">
    <NavItem label="Inbox" active={!screen.project && ui.at === 'tasks'} onclick={() => ui.showView('inbox')}>
      {#snippet icon(active)}<Icon name="inbox" size="xl" filled={active} />{/snippet}
    </NavItem>
    <NavItem label="Today" active={ui.at === 'today'} onclick={() => ui.showToday()}>
      {#snippet icon(active)}<Icon name="today" size="xl" filled={active} />{/snippet}
    </NavItem>
    <NavItem label="Upcoming" active={ui.at === 'upcoming'} onclick={() => ui.showUpcoming()}>
      {#snippet icon(active)}<Icon name="calendar" size="xl" filled={active} />{/snippet}
    </NavItem>
    <NavItem label="Calendar" active={ui.at === 'calendar'} onclick={() => ui.showCalendar()}>
      {#snippet icon(active)}<Icon name="calendar-week" size="xl" filled={active} />{/snippet}
    </NavItem>
  </NavSection>

  <NavSection title="Track">
    <NavItem label="Habits" active={ui.at === 'habits'} count={habitsLeft} onclick={() => ui.showHabits()}>
      {#snippet icon(active)}<Icon name="repeat" size="xl" filled={active} />{/snippet}
    </NavItem>
    <NavItem label="Review" active={ui.at === 'review'} onclick={() => ui.showReview()}>
      {#snippet icon(active)}<Icon name="chart" size="xl" filled={active} />{/snippet}
    </NavItem>
  </NavSection>

  <InterestsNav {screen} />

  {#snippet footer()}
    <div class="foot">
      <StatusDot class="sync" size="sm" live state={syncState.state} label={syncState.text} />
      <Button variant="ghost" size="sm" label="Archive" aria-current={ui.at === 'archive' ? 'page' : undefined} onclick={() => ui.showArchive()}>
        {#snippet icon()}<Icon name="archive" filled={ui.at === 'archive'} />{/snippet}
      </Button>
      <Button variant="ghost" size="sm" label="Settings" aria-current={ui.settings ? 'page' : undefined} onclick={() => (ui.settings = 'spaces')}>
        {#snippet icon()}<Icon name="settings" filled={ui.settings !== null} />{/snippet}
      </Button>
    </div>
  {/snippet}
</Sidebar>

<style>
  .foot {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .foot :global(.sync) {
    flex: 1;
    padding-left: var(--mica-space-4);
  }

  .new {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .new > :global(:first-child) {
    flex: 1;
  }
</style>
