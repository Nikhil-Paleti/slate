<script lang="ts">
  // The app on an iPhone: Today, Issues and Projects tabs at the bottom, a
  // floating + for quick-add, and spaces and search at the top. No board:
  // dragging cards on a phone is fiddly, and the list does the same work.
  import type { Screen } from '../lib/screen.svelte';
  import type { Issue } from '../lib/types';
  import type { Tab } from '../lib/ui.svelte';
  import HabitPanel from './HabitPanel.svelte';
  import HabitsPage from './HabitsPage.svelte';
  import IssueList from './IssueList.svelte';
  import IssuePanel from './IssuePanel.svelte';
  import ProjectsPage from './ProjectsPage.svelte';
  import RunningTimer from './RunningTimer.svelte';
  import TodayPage from './TodayPage.svelte';

  let { screen, open }: { screen: Screen; open: Issue | undefined } = $props();
  const ui = $derived(screen.ui);
  const habit = $derived.by(() => {
    const h = ui.habit ? screen.session.replica.habits.get(ui.habit) : undefined;
    return h && !h.deleted ? h : undefined;
  });

  const TABS: { tab: Tab; name: string }[] = [
    { tab: 'today', name: 'Today' },
    { tab: 'issues', name: 'Issues' },
    { tab: 'habits', name: 'Habits' },
    { tab: 'projects', name: 'Projects' },
  ];

  function show(tab: Tab) {
    if (tab === 'projects') ui.showProjects();
    else if (tab === 'habits') ui.showHabits();
    else if (tab === 'issues' && ui.page !== 'issues') ui.showView(ui.view);
    else ui.tab = tab;
  }
</script>

<div class="phone">
  <div class="top">
    <div class="seg" role="group" aria-label="Space">
      {#each screen.spaces as space (space.id)}
        <button type="button" class:on={screen.space === space.id} onclick={() => ui.showSpace(space.id)}>
          {space.name}
        </button>
      {/each}
      <button type="button" class:on={screen.space === 'all'} onclick={() => ui.showSpace('all')}>All</button>
    </div>
    <button type="button" class="round" aria-label="Search" onclick={() => (ui.palette = true)}>
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
        <circle cx="11" cy="11" r="6" /><path d="M20 20l-4.5-4.5" />
      </svg>
    </button>
    <button type="button" class="round" aria-label="Settings" onclick={() => (ui.settings = true)}>
      <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
        <circle cx="12" cy="5" r="1.4" /><circle cx="12" cy="12" r="1.4" /><circle cx="12" cy="19" r="1.4" />
      </svg>
    </button>
  </div>

  {#if screen.running && screen.runningIssue}
    <div class="timing"><RunningTimer {screen} /></div>
  {/if}

  <div class="body">
    {#if ui.tab === 'today'}
      <TodayPage {screen} />
    {:else if ui.tab === 'projects'}
      <ProjectsPage {screen} />
    {:else if ui.tab === 'habits'}
      <HabitsPage {screen} phone />
    {:else}
      <IssueList {screen} phone />
    {/if}
    {#if open && !open.deleted}
      <IssuePanel {screen} issue={open} />
    {:else if habit}
      <HabitPanel {screen} {habit} />
    {/if}
  </div>

  {#if !open && !habit}
    <button type="button" class="fab" aria-label="New issue" onclick={() => (ui.adding = '')}>
      <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" aria-hidden="true">
        <path d="M12 5v14M5 12h14" />
      </svg>
    </button>
  {/if}

  <nav class="tabs glass" aria-label="Tabs">
    {#each TABS as t (t.tab)}
      <button type="button" class:on={ui.tab === t.tab} aria-current={ui.tab === t.tab ? 'page' : undefined} onclick={() => show(t.tab)}>
        <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
          {#if t.tab === 'today'}
            <rect x="4" y="5" width="16" height="15" rx="3" /><path d="M4 10h16M9 3v4M15 3v4" />
          {:else if t.tab === 'habits'}
            <circle cx="12" cy="12" r="8" /><path d="M8.5 12.2l2.4 2.4 4.6-4.8" />
          {:else if t.tab === 'issues'}
            <path d="M8 7h11M8 12h11M8 17h11" /><circle cx="4.5" cy="7" r="1" /><circle cx="4.5" cy="12" r="1" /><circle cx="4.5" cy="17" r="1" />
          {:else}
            <rect x="4" y="4" width="7" height="7" rx="2" /><rect x="13" y="4" width="7" height="7" rx="2" />
            <rect x="4" y="13" width="7" height="7" rx="2" /><rect x="13" y="13" width="7" height="7" rx="2" />
          {/if}
        </svg>
        {t.name}
      </button>
    {/each}
  </nav>
</div>

<style>
  .phone {
    position: fixed;
    inset: 0;
    display: flex;
    flex-direction: column;
    background: var(--mica-bg-subtle);
    padding-top: env(safe-area-inset-top);
  }

  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
  }

  .seg {
    flex: 1;
    display: flex;
    padding: 2px;
    border-radius: 9px;
    background: var(--mica-gray-3);
    gap: 2px;
  }

  .seg button {
    flex: 1;
    padding: 6px 8px;
    border-radius: 7px;
    font-size: var(--mica-font-size-sm);
    font-weight: 500;
    color: var(--mica-text-2);
  }

  .seg button.on {
    background: var(--mica-raised);
    color: var(--mica-text);
    box-shadow: var(--mica-shadow-sm);
  }

  .round {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 50%;
    background: var(--mica-gray-3);
    color: var(--mica-text);
  }

  .timing {
    padding: 0 12px 8px;
  }

  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    position: relative;
    padding-bottom: calc(64px + env(safe-area-inset-bottom));
  }

  .fab {
    position: fixed;
    right: 18px;
    bottom: calc(80px + env(safe-area-inset-bottom));
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: 50%;
    background: var(--mica-accent);
    color: var(--mica-on-accent);
    box-shadow: var(--mica-shadow);
    z-index: 8;
  }

  .tabs {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    padding: 6px 8px calc(6px + env(safe-area-inset-bottom));
    border-radius: 0;
    z-index: 9;
  }

  .tabs button {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    padding: 4px;
    font-size: var(--mica-font-size-xs);
    font-weight: 500;
    color: var(--mica-text-2);
  }

  .tabs button.on {
    color: var(--mica-accent);
  }
</style>
