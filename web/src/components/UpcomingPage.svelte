<script lang="ts">
  // Everything dated from today on, a group per day, timed tasks first
  // with their times.
  import { EmptyState, ListGroup, PageHeader } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import { toggleTimer } from '../lib/time';
  import { upcoming } from '../lib/upcoming';
  import RowArchive from './RowArchive.svelte';
  import TaskRow from './TaskRow.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);
  const days = $derived(upcoming(screen.spaceTasks, screen.now));
</script>

<main class="upcoming">
  <PageHeader size="lg" title="Upcoming" description="Everything planned or due from today on" />

  {#each days as day (day.date)}
    <ListGroup title={day.name} count={day.tasks.length} collapsible={false}>
      {#each day.tasks as task (task.id)}
        <TaskRow
          {task}
          key={screen.key(task)}
          child={false}
          selected={ui.selected === task.id}
          labels={screen.labelsOf(task)}
          home={screen.homeOf(task)?.name}
          progress={screen.progressOf(task)}
          checklist={screen.checklistProgressOf(task)}
          time={screen.timeOf(task)}
          running={screen.timerOn(task.id) !== null}
          ontimer={() => toggleTimer(screen.session.replica, task.id, screen.session.replica.clock.now())}
          showSpace={screen.space === 'all'}
          now={screen.now}
          onselect={() => (ui.selected = task.id)}
          onopen={() => (ui.open = task.id)}
          brief
          day
          at={task.do_on ? task.do_at : null}
        >
          {#snippet putAway()}<RowArchive {screen} {task} />{/snippet}
        </TaskRow>
      {/each}
    </ListGroup>
  {:else}
    {#if screen.session.loaded}
      <EmptyState title="Nothing coming up" description="Give a task a Do on or due day to see it here." />
    {/if}
  {/each}
</main>

<style>
  .upcoming {
    flex: 1;
    min-width: 0;
    position: relative;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
    padding-bottom: var(--mica-space-6);
  }

  /* The lists' edges line up with the page's title. */
  .upcoming > :global(.mica-list-group) {
    margin: 0 var(--mica-space-4);
  }
</style>
