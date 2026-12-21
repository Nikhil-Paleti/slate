<script lang="ts">
  // A task or note as a card on a canvas, showing less as the canvas zooms
  // out: in full the board card's top line, title and what's due; compact,
  // its status and title; in the overview, its title alone, kept readable.
  import { Card, Icon, StatusIcon } from 'mica';
  import type { CanvasDetail } from 'mica/canvas';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Task } from '../lib/types';
  import { dueLabel } from '../lib/view';

  let {
    screen,
    task,
    detail,
    selected,
    livesIn,
  }: {
    screen: Screen;
    task: Task;
    detail: CanvasDetail;
    selected: boolean;
    /** The task's own project or interest, when that's another one than the canvas's. */
    livesIn: string | null;
  } = $props();

  const key = $derived(screen.key(task));
  const note = $derived(isNote(task));
  const due = $derived(note ? null : dueLabel(task, screen.now));
  /** A note's first lines, as plain text. */
  const excerpt = $derived(
    note
      ? task.description
          .replace(/[#>*_`[\]]/g, '')
          .replace(/\(https?:[^)]*\)/g, '')
          .trim()
      : '',
  );
</script>

<Card size="sm" {selected} class="canvas-card" data-detail={detail}>
  {#if detail === 'overview'}
    <span class="title mica-canvas-readable">{task.title || 'Untitled'}</span>
  {:else}
    <span class="top">
      {#if note}<Icon name="note" size="sm" />{:else}<StatusIcon status={task.status} />{/if}
      {#if detail === 'full'}<span class="key">{key}</span>{/if}
    </span>
    <span class="title" class:done={task.status === 'done' && !note}>{task.title || 'Untitled'}</span>
    {#if detail === 'full'}
      {#if excerpt}<span class="excerpt">{excerpt}</span>{/if}
      {#if due || livesIn}
        <span class="foot">
          {#if livesIn}<span class="lives">Lives in {livesIn}</span>{/if}
          {#if due}<span class="due" class:urgent={due.urgent}>{due.text}</span>{/if}
        </span>
      {/if}
    {/if}
  {/if}
</Card>

<style>
  :global(.canvas-card) {
    height: 100%;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-1);
    overflow: hidden;
  }

  .top {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .key {
    font-family: var(--mica-font-mono);
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-3);
  }

  .title {
    font-weight: var(--mica-weight-medium);
    overflow-wrap: anywhere;
  }

  .done {
    color: var(--mica-text-3);
  }

  .excerpt {
    color: var(--mica-text-2);
    font-size: var(--mica-font-size-sm);
    overflow: hidden;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 6;
    line-clamp: 6;
    white-space: pre-line;
  }

  .foot {
    display: flex;
    justify-content: space-between;
    gap: var(--mica-space-2);
    margin-top: auto;
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-2);
  }

  .urgent {
    color: var(--mica-danger-text);
  }
</style>
