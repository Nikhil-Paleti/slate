<script lang="ts" module>
  /** Where a task is among those on the page it was opened from, counted from 1. */
  export interface Place {
    at: number;
    of: number;
  }
</script>

<script lang="ts">
  // A task or note over the whole page, with a way back to where it was
  // opened from. The page behind stays as it was, so its scroll place and a
  // canvas's view are still there on the way back. TaskBody is the task
  // itself. Escape, J and K are the app's, in App.
  import { Badge, Button, Icon, StatusIcon } from 'mica';
  import { taskArchived } from '../lib/archive';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import TaskBody from './TaskBody.svelte';

  let {
    screen,
    task,
    place,
    onstep,
  }: {
    screen: Screen;
    task: Task;
    /** Null hides next and previous, for a task that isn't on the page behind. */
    place: Place | null;
    /** To the next task on the page behind, or the previous one. */
    onstep: (by: 1 | -1) => void;
  } = $props();
  const ui = $derived(screen.ui);
  const key = $derived(screen.key(task));
  const project = $derived(screen.projectOf(task));
  /** Archived itself or with its parent, project or interest. */
  const archived = $derived(taskArchived(task, screen.session.replica));
  let root: HTMLElement | undefined = $state();

  // Focus comes in with each task, so the screen reader names it and the keys act on it.
  $effect(() => {
    void task.id;
    root?.focus({ preventScroll: true });
  });
</script>

<section class="task-page" aria-label="{key} {task.title}" tabindex="-1" bind:this={root}>
  <header class="bar">
    <Button variant="ghost" size="lg" label="Back" onclick={() => ui.back()}>
      {#snippet icon()}<Icon name="arrow-left" />{/snippet}
    </Button>
    <StatusIcon status={task.status} />
    <span class="id mono">{key}</span>
    {#if project}<span class="where">{project.name}</span>{/if}
    {#if archived}<Badge color="gray" variant="soft">Archived</Badge>{/if}
    {#if place}
      <div class="steps">
        <span class="at">{place.at} of {place.of}</span>
        <Button variant="ghost" size="lg" label="Previous" title="Previous (K)" disabled={place.at <= 1} onclick={() => onstep(-1)}>
          {#snippet icon()}<Icon name="chevron-left" />{/snippet}
        </Button>
        <Button variant="ghost" size="lg" label="Next" title="Next (J)" disabled={place.at >= place.of} onclick={() => onstep(1)}>
          {#snippet icon()}<Icon name="chevron-right" />{/snippet}
        </Button>
      </div>
    {/if}
  </header>
  <div class="content">
    <!-- Each task starts at its top, with nothing half typed from the last one. -->
    {#key task.id}
      <TaskBody {screen} {task} page onclose={() => ui.back()} />
    {/key}
  </div>
</section>

<style>
  .task-page {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    /* Keep clear of the notch, status bar and home bar on iPad and iPhone. */
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) 0;
    outline: none;
  }

  .bar {
    flex: none;
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    min-height: var(--mica-header-height);
    padding: var(--mica-space-1);
  }

  .id {
    font-size: var(--mica-font-size-xs);
    font-weight: 500;
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
  }

  .where {
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .steps {
    flex: none;
    display: flex;
    align-items: center;
    margin-left: auto;
  }

  .at {
    padding-right: var(--mica-space-2);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    font-variant-numeric: tabular-nums;
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
  }

  /* TaskBody lays itself out by this width, not the window's: the sidebar takes some. */
  .content {
    flex: 1;
    min-height: 0;
    container: task-page / inline-size;
  }
</style>
