<script lang="ts">
  // The app on an iPhone: Today, Issues, Habits and Projects tabs at the
  // bottom with the same New menu as the sidebar, and spaces and search at
  // the top. No board: dragging cards on a phone is fiddly, and the list
  // does the same work.
  import { Button, Menu, SegmentedControl, TabBar, type Tab as BarTab } from 'mica';
  import { newMenu } from '../lib/palette';
  import type { Screen } from '../lib/screen.svelte';
  import type { Issue } from '../lib/types';
  import type { Tab } from '../lib/ui.svelte';
  import type { SpaceChoice } from '../lib/view';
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

  const TABS: BarTab<Tab>[] = [
    { value: 'today', label: 'Today' },
    { value: 'issues', label: 'Issues' },
    { value: 'habits', label: 'Habits' },
    { value: 'projects', label: 'Projects' },
  ];
  const spaces = $derived([
    ...screen.spaces.map((s) => ({ value: s.id as SpaceChoice, label: s.name })),
    { value: 'all' as SpaceChoice, label: 'All' },
  ]);

  function show(tab: Tab) {
    if (tab === 'projects') ui.showProjects();
    else if (tab === 'habits') ui.showHabits();
    else if (tab === 'issues' && ui.page !== 'issues') ui.showView(ui.view);
    else ui.tab = tab;
  }
</script>

<div class="phone">
  <div class="top">
    <SegmentedControl label="Space" fill class="spaces" options={spaces} value={screen.space ?? undefined} onchange={(s) => ui.showSpace(s)} />
    <Button variant="ghost" size="lg" label="Search" onclick={() => (ui.palette = true)}>
      {#snippet icon()}
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="11" cy="11" r="6" /><path d="M20 20l-4.5-4.5" /></svg>
      {/snippet}
    </Button>
    <Button variant="ghost" size="lg" label="Settings" onclick={() => (ui.settings = true)}>
      {#snippet icon()}
        <svg viewBox="0 0 24 24" fill="currentColor"><circle cx="12" cy="5" r="1.6" /><circle cx="12" cy="12" r="1.6" /><circle cx="12" cy="19" r="1.6" /></svg>
      {/snippet}
    </Button>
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

  <TabBar tabs={TABS} value={ui.tab} onchange={show} label="Tabs">
    {#snippet icon(tab)}
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
        {#if tab.value === 'today'}
          <rect x="4" y="5" width="16" height="15" rx="3" /><path d="M4 10h16M9 3v4M15 3v4" />
        {:else if tab.value === 'habits'}
          <circle cx="12" cy="12" r="8" /><path d="M8.5 12.2l2.4 2.4 4.6-4.8" />
        {:else if tab.value === 'issues'}
          <path d="M8 7h11M8 12h11M8 17h11" /><circle cx="4.5" cy="7" r="1" /><circle cx="4.5" cy="12" r="1" /><circle cx="4.5" cy="17" r="1" />
        {:else}
          <rect x="4" y="4" width="7" height="7" rx="2" /><rect x="13" y="4" width="7" height="7" rx="2" />
          <rect x="4" y="13" width="7" height="7" rx="2" /><rect x="13" y="13" width="7" height="7" rx="2" />
        {/if}
      </svg>
    {/snippet}
    {#snippet action()}
      {#if !open && !habit}
        <Menu label="New" align="end" items={newMenu(ui)}>
          {#snippet trigger(props)}
            <Button {...props as object} variant="primary" size="lg" label="New">
              {#snippet icon()}
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4"><path d="M12 5v14M5 12h14" /></svg>
              {/snippet}
            </Button>
          {/snippet}
        </Menu>
      {/if}
    {/snippet}
  </TabBar>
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
    gap: var(--mica-space-2);
    padding: var(--mica-space-2) var(--mica-space-3);
  }

  .top :global(.spaces) {
    flex: 1;
  }

  .timing {
    padding: 0 var(--mica-space-3) var(--mica-space-2);
  }

  /* Room for the floating tab bar. */
  .body {
    flex: 1;
    min-height: 0;
    display: flex;
    position: relative;
    padding-bottom: calc(76px + env(safe-area-inset-bottom));
  }
</style>
