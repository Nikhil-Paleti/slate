<script lang="ts">
  import type { Screen } from '../lib/screen.svelte';
  import { VIEW_NAMES, projectColor, type ViewName } from '../lib/view';
  import RunningTimer from './RunningTimer.svelte';
  import ProgressRing from './icons/ProgressRing.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const sync = $derived(screen.session.sync);
  const VIEWS: ViewName[] = ['all', 'in_progress', 'due_soon', 'agents'];
  /** Habits still to do today. */
  const habitsLeft = $derived(
    [...screen.habitStats.values()].filter((s) => s.today.due && !s.today.done && !s.today.skipped).length,
  );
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

<aside>
  <div class="seg" role="group" aria-label="Space">
    {#each screen.spaces as space (space.id)}
      <button type="button" class:on={screen.space === space.id} onclick={() => ui.showSpace(space.id)}>
        {space.name}
      </button>
    {/each}
    <button type="button" class:on={screen.space === 'all'} onclick={() => ui.showSpace('all')}>All</button>
  </div>

  <div class="acts">
    <button type="button" class="nv" onclick={() => (ui.palette = true)}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
        <circle cx="11" cy="11" r="6" /><path d="M20 20l-4.5-4.5" />
      </svg>
      Search or jump<span class="kbd">⌘K</span>
    </button>
    <button type="button" class="nv" onclick={() => (ui.adding = '')}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
        <path d="M12 5v14M5 12h14" />
      </svg>
      New issue<span class="kbd">C</span>
    </button>
  </div>

  <nav aria-label="Views">
    <div class="cap">Views</div>
    {#each VIEWS as view (view)}
      <button
        type="button"
        class="nv"
        class:on={!screen.project && ui.page === 'issues' && ui.view === view}
        class:agents={view === 'agents' && screen.counts.agents > 0}
        onclick={() => ui.showView(view)}
      >
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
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
        {VIEW_NAMES[view]}<span class="n">{screen.counts[view] || ''}</span>
      </button>
    {/each}
  </nav>

  <nav aria-label="Habits">
    <button type="button" class="nv" class:on={ui.page === 'habits'} onclick={() => ui.showHabits()}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
        <circle cx="12" cy="12" r="8" /><path d="M8.5 12.2l2.4 2.4 4.6-4.8" />
      </svg>
      Habits<span class="n">{habitsLeft || ''}</span>
    </button>
  </nav>

  <nav aria-label="Projects">
    <div class="cap">Projects</div>
    <button type="button" class="nv" class:on={ui.page === 'projects' && !ui.project} onclick={() => ui.showProjects()}>
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
        <rect x="4" y="4" width="7" height="7" rx="2" /><rect x="13" y="4" width="7" height="7" rx="2" />
        <rect x="4" y="13" width="7" height="7" rx="2" /><rect x="13" y="13" width="7" height="7" rx="2" />
      </svg>
      All projects<span class="n">{screen.projects.length || ''}</span>
    </button>
    {#each screen.projects as project (project.id)}
      {@const p = screen.projectProgress.get(project.id)}
      <button
        type="button"
        class="nv"
        class:on={ui.project === project.id}
        style:--c={projectColor(project.id)}
        onclick={() => ui.showProject(project.id)}
      >
        <ProgressRing done={p?.done ?? 0} total={p?.total ?? 0} />
        <span class="name">{project.name}</span>
      </button>
    {/each}
  </nav>

  <div class="bottom">
    <RunningTimer {screen} />
    <div class="foot">
      <div class="sync" class:online={sync.connection === 'online'} role="status">{syncText}</div>
      <button type="button" class="gear" aria-label="Settings" title="Settings" onclick={() => (ui.settings = true)}>
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
          <circle cx="12" cy="12" r="3" />
          <path
            d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"
          />
        </svg>
      </button>
    </div>
  </div>
</aside>

<style>
  aside {
    width: var(--mica-sidebar-width);
    flex: none;
    padding: max(14px, env(safe-area-inset-top)) 10px max(14px, env(safe-area-inset-bottom))
      calc(10px + env(safe-area-inset-left));
    display: flex;
    flex-direction: column;
    gap: 14px;
    border-right: 1px solid var(--mica-line);
    overflow-y: auto;
    background: var(--mica-glass);
    backdrop-filter: var(--mica-glass-filter);
    -webkit-backdrop-filter: var(--mica-glass-filter);
  }

  .seg {
    display: flex;
    padding: 2px;
    border-radius: 9px;
    background: var(--mica-gray-3);
    gap: 2px;
  }

  .seg button {
    flex: 1;
    min-width: 0;
    padding: 5px 8px;
    border-radius: 7px;
    font-size: var(--mica-font-size-sm);
    font-weight: 500;
    color: var(--mica-text-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .seg button.on {
    background: var(--mica-raised);
    color: var(--mica-text);
    box-shadow: var(--mica-shadow-sm);
  }

  .cap {
    font-size: var(--mica-font-size-xs);
    font-weight: 600;
    color: var(--mica-text-2);
    padding: 0 10px 2px;
  }

  .nv {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 6px 10px;
    border-radius: var(--mica-radius-md);
    font-size: 13px;
    color: var(--mica-text);
    text-align: left;
    min-height: 32px;
  }

  .nv:hover {
    background: var(--mica-gray-3);
  }

  .nv.on {
    background: var(--mica-accent-soft);
  }

  .nv svg {
    flex: none;
    color: var(--mica-text-2);
  }

  .nv.agents svg {
    color: var(--agent);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .nv .kbd {
    margin-left: auto;
  }

  .n {
    margin-left: auto;
    color: var(--mica-text-2);
    font-size: 12px;
  }

  .bottom {
    margin-top: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .foot {
    display: flex;
    align-items: center;
  }

  .gear {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: var(--mica-radius-md);
    color: var(--mica-text-2);
  }

  .gear:hover {
    background: var(--mica-gray-3);
  }

  .sync {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    font-size: 12px;
    color: var(--mica-text-2);
  }

  .sync::before {
    content: '';
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--mica-gray-5);
  }

  .sync.online::before {
    background: var(--mica-ok);
  }
</style>
