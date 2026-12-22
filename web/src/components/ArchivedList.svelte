<script lang="ts">
  // Archived tasks and notes at the foot of a page, folded, the last one
  // archived on top. A row opens it; Unarchive brings it back to the page's lists.
  import { Button, Icon, ListGroup, ListRow } from 'mica';
  import { unarchiveTask } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Task } from '../lib/types';
  import { dayLabel } from '../lib/view';

  let { screen, tasks }: { screen: Screen; tasks: Task[] } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  let collapsed = $state(true);

  const shown = $derived([...tasks].sort((a, b) => (b.archived_at ?? 0) - (a.archived_at ?? 0)));
</script>

{#if shown.length}
  <ListGroup title="Archived" count={shown.length} bind:collapsed>
    {#each shown as task (task.id)}
      <ListRow muted data-task={task.id} onclick={() => ((ui.selected = task.id), (ui.open = task.id))}>
        {#snippet leading()}<Icon name={isNote(task) ? 'note' : 'checklist'} size="lg" />{/snippet}
        <span class="title">{#if !isNote(task)}<span class="key mono">{screen.key(task)}</span>{' '}{/if}{task.title || 'Untitled'}</span>
        {#snippet end()}
          {#if task.archived_at != null}
            <span class="day">Archived {dayLabel(task.archived_at, screen.now)}</span>
            <Button variant="ghost" size="sm" onclick={(e: MouseEvent) => (e.stopPropagation(), unarchiveTask(replica, task))}>Unarchive</Button>
          {/if}
        {/snippet}
      </ListRow>
    {/each}
  </ListGroup>
{/if}

<style>
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .key {
    color: var(--mica-on-surface-variant);
  }

  .day {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
  }
</style>
