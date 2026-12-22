<script lang="ts">
  // Archived work at the foot of a page, folded: closed projects first, then
  // tasks and notes, newest first. A row opens it; Reopen or Unarchive brings
  // it back to the page's lists.
  import { Button, Icon, ListGroup, ListRow } from 'mica';
  import { unarchiveTask } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import { bringTopicBack } from '../lib/topic-menus';
  import { isNote, type Project, type Task } from '../lib/types';
  import { dayLabel } from '../lib/view';

  let { screen, tasks = [], projects = [] }: { screen: Screen; tasks?: Task[]; projects?: Project[] } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  let collapsed = $state(true);

  const newest = <T extends { archived_at: number | null }>(list: T[]) =>
    [...list].sort((a, b) => (b.archived_at ?? 0) - (a.archived_at ?? 0));
  const shownProjects = $derived(newest(projects));
  const shownTasks = $derived(newest(tasks));
  const count = $derived(projects.length + tasks.length);
</script>

{#if count}
  <ListGroup title="Archived" {count} bind:collapsed>
    {#each shownProjects as p (p.id)}
      <ListRow muted onclick={() => ui.showProject(p.id)}>
        {#snippet leading()}<Icon name="projects" size="lg" />{/snippet}
        <span class="title">{p.name}</span>
        {#snippet end()}
          {#if p.archived_at != null}
            <span class="day">Closed {dayLabel(p.archived_at, screen.now)}</span>
            <Button variant="ghost" size="sm" onclick={(e: MouseEvent) => (e.stopPropagation(), bringTopicBack(screen, p))}>Reopen</Button>
          {/if}
        {/snippet}
      </ListRow>
    {/each}
    {#each shownTasks as task (task.id)}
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
