<script lang="ts">
  import { AppMark, Button, Icon, Menu, NavItem, NavSection, Sidebar, StatusDot, type DotState } from 'mica';
  import '../lib/glyphs';
  import { newMenu } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import SpacesNav from './SpacesNav.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const sync = $derived(screen.session.sync);
  /** Habits still to do today. */
  const habitsLeft = $derived(
    [...screen.habitStats.values()].filter((s) => s.today.due && !s.today.done && !s.today.skipped).length,
  );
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

<Sidebar label="Sidebar" bind:collapsed={() => ui.menuCollapsed, (folded) => ui.menuCollapsed !== folded && ui.toggleMenu()}>
  {#snippet brand()}
    <div class="brand">
      <AppMark name="slate" bare decorative>
        {#snippet mark()}
          <!-- public/favicon.svg. -->
          <svg viewBox="0 0 96 96">
            <path fill="#2f74fa" d="M24.14 22.78L32.99 22.78A3.37 3.37 0 0 1 36.31 26.73L35.46 31.55A22.14 22.14 0 0 0 53.42 57.2L70.44 60.2A3.37 3.37 0 0 1 73.22 63.52L73.22 71.86A22.14 22.14 0 0 1 51.09 94L24.14 94A22.14 22.14 0 0 1 2 71.86L2 44.91A22.14 22.14 0 0 1 24.14 22.78Z" />
            <path fill="#fb9800" d="M63.11 2.22L82.07 5.56A14.44 14.44 0 0 1 93.78 22.29L90.44 41.24A14.44 14.44 0 0 1 73.71 52.96L54.76 49.61A14.44 14.44 0 0 1 43.04 32.89L46.39 13.93A14.44 14.44 0 0 1 63.11 2.22Z" />
          </svg>
        {/snippet}
      </AppMark>
      slate
    </div>
  {/snippet}

  {#snippet header(folded)}
    <div class="new" class:folded>
      <Menu label="New" items={newMenu(ui)}>
        {#snippet trigger(props)}
          {#if folded}
            <Button {...props as object} label="New">
              {#snippet icon()}<Icon name="plus" />{/snippet}
            </Button>
          {:else}
            <Button {...props as object}>
              {#snippet icon()}<Icon name="plus" />{/snippet}
              New
            </Button>
          {/if}
        {/snippet}
      </Menu>
      <Button variant="ghost" label="Search" onclick={() => (ui.palette = true)}>
        {#snippet icon()}<Icon name="search" />{/snippet}
      </Button>
    </div>
  {/snippet}

  <NavSection title="Plan">
    <NavItem label="Inbox" active={!screen.topic && ui.at === 'tasks'} onclick={() => ui.showInbox()}>
      {#snippet icon(active)}<Icon name="inbox" size="xl" filled={active} />{/snippet}
    </NavItem>
    <NavItem label="Notes" active={ui.at === 'notes'} onclick={() => ui.showNotes()}>
      {#snippet icon(active)}<Icon name="note" size="xl" filled={active} />{/snippet}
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

  <SpacesNav {screen} />

  {#snippet footer(folded)}
    <!-- Folded, the menu is 56px wide: the buttons stack, and the sync words go to the dot's tooltip. -->
    <div class="foot" class:folded>
      <StatusDot class="sync" size="sm" live state={syncState.state} label={syncState.text} hideLabel={folded} />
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

  /* The logo sits beside mica's menu button. */
  .brand {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    font: var(--mica-type-title-medium);
    letter-spacing: var(--mica-tracking-title-medium);
  }

  .new {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .new:not(.folded) > :global(:first-child) {
    flex: 1;
  }

  .new.folded,
  .foot.folded {
    flex-direction: column;
  }

  .foot.folded :global(.sync) {
    flex: none;
    padding-left: 0;
  }
</style>
