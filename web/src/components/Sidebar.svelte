<script lang="ts">
  import { Button, Menu, NavItem, NavSection, ProgressRing, SegmentedControl, Sidebar } from 'mica';
  import { MOD } from '../lib/keys';
  import { newMenu } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import type { SpaceChoice } from '../lib/view';
  import { VIEW_NAMES, projectColor, type ViewName } from '../lib/view';
  import RunningTimer from './RunningTimer.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const sync = $derived(screen.session.sync);
  const VIEWS: ViewName[] = ['all', 'in_progress', 'due_soon', 'agents'];
  /** Views whose count is work waiting on the person; the rest show none. */
  const WAITING: ViewName[] = ['due_soon', 'agents'];
  /** Habits still to do today. */
  const habitsLeft = $derived(
    [...screen.habitStats.values()].filter((s) => s.today.due && !s.today.done && !s.today.skipped).length,
  );
  const spaces = $derived([
    ...screen.spaces.map((s) => ({ value: s.id as SpaceChoice, label: s.name })),
    { value: 'all' as SpaceChoice, label: 'All' },
  ]);
  const host = typeof location === 'undefined' ? 'slate' : location.host;

  const syncText = $derived(
    {
      connecting: 'Connecting…',
      online: `Synced to ${host}`,
      offline: 'Offline. Changes are kept here.',
      'signed-out': 'Signing you in again…',
    }[sync.connection],
  );
</script>

<Sidebar label="Sidebar">
  {#snippet header()}
    <SegmentedControl label="Space" size="sm" fill options={spaces} value={screen.space ?? undefined} onchange={(s) => ui.showSpace(s)} />
    <div class="new">
      <Menu label="New" items={newMenu(ui)}>
        {#snippet trigger(props)}
          <Button {...props as object}>
            {#snippet icon()}
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 5v14M5 12h14" /></svg>
            {/snippet}
            New
          </Button>
        {/snippet}
      </Menu>
    </div>
  {/snippet}

  <NavSection label="Search">
    <NavItem label="Search or jump" hint={[MOD, 'K']} onclick={() => (ui.palette = true)}>
      {#snippet icon()}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="11" cy="11" r="6" /><path d="M20 20l-4.5-4.5" /></svg>
      {/snippet}
    </NavItem>
  </NavSection>

  <NavSection title="Views">
    {#each VIEWS as view (view)}
      <NavItem
        label={VIEW_NAMES[view]}
        active={!screen.project && ui.page === 'issues' && ui.view === view}
        count={WAITING.includes(view) ? screen.counts[view] : undefined}
        onclick={() => ui.showView(view)}
      >
        {#snippet icon()}
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" class:agents={view === 'agents' && screen.counts.agents > 0}>
            {#if view === 'all'}
              <rect x="4" y="4" width="16" height="16" rx="4" />
            {:else if view === 'in_progress'}
              <circle cx="12" cy="12" r="8" /><path d="M12 4a8 8 0 0 1 0 16z" fill="currentColor" />
            {:else if view === 'due_soon'}
              <circle cx="12" cy="12" r="8" /><path d="M12 8v4l3 2" />
            {:else}
              <path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z" />
              <path d="M19 15l.7 2 2 .7-2 .7-.7 2-.7-2-2-.7 2-.7z" />
            {/if}
          </svg>
        {/snippet}
      </NavItem>
    {/each}
    <NavItem label="Habits" active={ui.page === 'habits'} count={habitsLeft} onclick={() => ui.showHabits()}>
      {#snippet icon()}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="8" /><path d="M8.5 12.2l2.4 2.4 4.6-4.8" /></svg>
      {/snippet}
    </NavItem>
  </NavSection>

  <NavSection title="Projects">
    <NavItem label="All projects" active={ui.page === 'projects' && !ui.project} onclick={() => ui.showProjects()}>
      {#snippet icon()}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <rect x="4" y="4" width="7" height="7" rx="2" /><rect x="13" y="4" width="7" height="7" rx="2" />
          <rect x="4" y="13" width="7" height="7" rx="2" /><rect x="13" y="13" width="7" height="7" rx="2" />
        </svg>
      {/snippet}
    </NavItem>
    {#each screen.projects as project (project.id)}
      {@const p = screen.projectProgress.get(project.id)}
      <NavItem label={project.name} active={ui.project === project.id} onclick={() => ui.showProject(project.id)}>
        {#snippet icon()}
          <ProgressRing value={p?.done ?? 0} max={p?.total ?? 0} size={16} color={projectColor(project.id)} />
        {/snippet}
      </NavItem>
    {/each}
  </NavSection>

  {#snippet footer()}
    <RunningTimer {screen} />
    <div class="foot">
      <small class="sync" role="status">{syncText}</small>
      <Button variant="ghost" size="sm" label="Settings" onclick={() => (ui.settings = true)}>
        {#snippet icon()}
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <circle cx="12" cy="12" r="3" />
            <path
              d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"
            />
          </svg>
        {/snippet}
      </Button>
    </div>
  {/snippet}
</Sidebar>

<style>
  .agents {
    color: var(--agent);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .sync {
    flex: 1;
    min-width: 0;
    padding-left: 10px;
    color: var(--mica-text-2);
  }

  .new {
    display: flex;
    flex-direction: column;
  }
</style>
