<script lang="ts">
  // A task or note as a card on a canvas, showing less as the canvas zooms
  // out: in full the board card's top line, title and what's due; compact,
  // its status and title; in the overview, its title alone, kept readable.
  import 'mica/prose.css';
  import { Card, Icon, StatusIcon } from 'mica';
  import type { CanvasDetail } from 'mica/canvas';
  import { renderMarkdown } from '../lib/markdown';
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
  /** A note's Markdown, drawn as it is in the task panel; the card shows as much as fits. */
  const excerpt = $derived(note && task.description.trim() ? renderMarkdown(task.description) : '');

  /** Marks the note as cut while it doesn't fit, so only then does its end fade. */
  function cut(node: HTMLElement, _html: string) {
    // A card with room for one line shows that line whole; the fade only ends a longer run of text.
    const check = () => {
      const line = parseFloat(getComputedStyle(node).lineHeight) || 20;
      node.classList.toggle('cut', node.scrollHeight > node.clientHeight + 1 && node.clientHeight >= 2 * line);
    };
    const seen = new ResizeObserver(check);
    seen.observe(node);
    check();
    return { update: () => queueMicrotask(check), destroy: () => seen.disconnect() };
  }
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
      <!-- Safe: renderMarkdown escapes everything and adds only its own tags. -->
      {#if excerpt}<div class="excerpt mica-prose" use:cut={excerpt}>{@html excerpt}</div>{/if}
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

  /* Long titles end in "…" after a few lines, and in the overview after two. */
  .title {
    font-weight: var(--mica-weight-medium);
    overflow-wrap: anywhere;
    flex: none;
    overflow: hidden;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  :global(.canvas-card[data-detail='overview']) .title {
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .done {
    color: var(--mica-text-3);
  }

  /* As much of the note as the card has room for, fading out where it's cut rather than slicing a line. */
  .excerpt {
    flex: 1 1 auto;
    min-height: 1lh;
    max-height: 12lh;
    overflow: hidden;
    color: var(--mica-text-2);
    font-size: var(--mica-font-size-sm);
  }

  .excerpt:global(.cut) {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 1lh), transparent);
  }

  .excerpt :global(h1),
  .excerpt :global(h2),
  .excerpt :global(h3),
  .excerpt :global(h4) {
    font-size: inherit;
    margin-block: 0;
  }

  .excerpt :global(:first-child) {
    margin-top: 0;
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
