<script lang="ts">
  // A task or note as a card on a canvas, showing less as the canvas zooms
  // out. In full: its status (ringed in its priority's color) or note mark,
  // key and time; title; a note's Markdown and the site it points to; labels,
  // how far its subtasks and checklist are, and how many of its links go off
  // the canvas; where it lives and when it's due. Compact: status and title.
  // The overview: its title alone, readable.
  // A task's card always fits its content; only a note can be given a height.
  import 'mica/prose.css';
  import { Badge, Card, Icon, ProgressCount, StatusIcon } from 'mica';
  import type { CanvasDetail } from 'mica/canvas';
  import { renderMarkdown } from '../lib/markdown';
  import type { Screen } from '../lib/screen.svelte';
  import { showPictures, usePictures } from '../lib/show-pictures.svelte';
  import { isNote, type Task } from '../lib/types';
  import { dueLabel } from '../lib/view';
  import type { OffLink } from '../lib/canvas';
  import OffCanvasLinks from './OffCanvasLinks.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import TimeBadge from './TimeBadge.svelte';

  let {
    screen,
    task,
    detail,
    selected,
    faded = false,
    livesIn,
    away = [],
    onopen,
    onput,
    sized = false,
  }: {
    screen: Screen;
    task: Task;
    detail: CanvasDetail;
    selected: boolean;
    /** Drawn faded: done work, or while the page is filtered, what doesn't fit. */
    faded?: boolean;
    /** The task's own project or interest, when that's another one than the canvas's. */
    livesIn: string | null;
    /** Work it's linked to that isn't on this canvas. */
    away?: readonly OffLink[];
    onopen: (id: string) => void;
    onput: (task: Task) => void;
    /** Given a height (a resized note): its notes fill the card; else a few lines show. */
    sized?: boolean;
  } = $props();

  const pictures = usePictures();
  const key = $derived(screen.key(task));
  const note = $derived(isNote(task));
  const due = $derived(note ? null : dueLabel(task, screen.now));
  const labels = $derived(screen.labelsOf(task));
  const subtasks = $derived(screen.progressOf(task));
  const checklist = $derived(screen.checklistProgressOf(task));
  /** The site the first link in its notes points to, like "arxiv.org". */
  const host = $derived.by(() => {
    const url = task.description.match(/https?:\/\/[^\s)>\]]+/)?.[0];
    try {
      return url ? new URL(url).hostname.replace(/^www\./, '') : null;
    } catch {
      return null;
    }
  });
  /**
   * A note's Markdown, drawn as it is in the task panel; the card shows as
   * much as fits. A line that is only a link is left out, since the site
   * shows under it.
   */
  const excerpt = $derived.by(() => {
    if (!note) return '';
    const text = task.description
      .split('\n')
      .filter((line) => !/^\s*<?https?:\/\/\S+>?\s*$/.test(line))
      .join('\n')
      .trim();
    return text ? renderMarkdown(text) : '';
  });

  /** Marks the note as cut while it doesn't fit, so only then does its end fade. */
  function cut(node: HTMLElement, _html: string) {
    // A card with room for one line ends that line in "…"; the fade only ends a longer run of text.
    const check = () => {
      const line = parseFloat(getComputedStyle(node).lineHeight) || 20;
      const over = node.scrollHeight > node.clientHeight + 1;
      node.classList.toggle('cut', over && node.clientHeight >= 2 * line);
      node.classList.toggle('one', over && node.clientHeight < 2 * line);
    };
    const seen = new ResizeObserver(check);
    seen.observe(node);
    check();
    return { update: () => queueMicrotask(check), destroy: () => seen.disconnect() };
  }
</script>

<Card size="sm" {selected} muted={faded} class="canvas-card" data-detail={detail}>
  {#if detail === 'overview'}
    <span class="title mica-canvas-readable">{task.title || 'Untitled'}</span>
  {:else}
    <span class="top">
      {#if note}<Icon name="note" size="lg" />{:else}<StatusIcon status={task.status} priority={task.priority} />{/if}
      {#if detail === 'full'}
        <span class="key">{key}</span>
        {#if !note}
          <span class="end">
            <TimeBadge
              compact
              time={screen.timeOf(task)}
              running={screen.timerOn(task.id) !== null}
              estimate={task.estimate}
              label="Time on {key}"
            />
          </span>
        {/if}
      {/if}
    </span>
    <span class="title">{task.title || 'Untitled'}</span>
    {#if detail === 'full'}
      <!-- Safe: renderMarkdown escapes everything and adds only its own tags. -->
      {#if excerpt}<div class="excerpt mica-prose" class:short={!sized} use:cut={excerpt} {@attach showPictures(pictures, excerpt)}>{@html excerpt}</div>{/if}
      {#if host}<span class="host"><Icon name="link" />{host}</span>{/if}
      {#if labels.length || subtasks || checklist || away.length}
        <span class="meta">
          {#each labels as label (label.id)}<Badge color={label.color || 'gray'} size="sm">{label.name}</Badge>{/each}
          {#if subtasks}
            <ProgressCount
              value={subtasks.done}
              max={subtasks.total}
              label="Subtasks {subtasks.done} of {subtasks.total} done"
            />
          {/if}
          {#if checklist}<ChecklistCount progress={checklist} />{/if}
          {#if away.length}<OffCanvasLinks {screen} links={away} {onopen} {onput} card />{/if}
        </span>
      {/if}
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
    color: var(--mica-on-surface-variant);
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

  /* As much of the note as the card has room for, fading out where it's cut rather than slicing a line. */
  .excerpt {
    flex: 1 1 auto;
    min-height: 1lh;
    max-height: 12lh;
    overflow: hidden;
    color: var(--mica-on-surface-variant);
    font-size: var(--mica-font-size-sm);
  }

  .excerpt.short {
    max-height: 4lh;
  }

  .excerpt:global(.cut) {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 1lh), transparent);
  }

  .excerpt:global(.one) > :global(:first-child) {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .excerpt :global(h1),
  .excerpt :global(h2),
  .excerpt :global(h3),
  .excerpt :global(h4) {
    font: inherit;
    font-weight: var(--mica-weight-medium);
    letter-spacing: inherit;
    margin-block: 0;
  }

  .excerpt :global(:first-child) {
    margin-top: 0;
  }

  .end {
    margin-left: auto;
  }

  .host {
    display: flex;
    align-items: center;
    gap: var(--mica-space-1);
    color: var(--mica-on-surface-variant);
    font-size: var(--mica-font-size-sm);
    flex: none;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-1);
    flex: none;
  }

  .foot {
    display: flex;
    justify-content: space-between;
    gap: var(--mica-space-2);
    margin-top: auto;
    font-size: var(--mica-font-size-xs);
    color: var(--mica-on-surface-variant);
  }

  .urgent {
    color: var(--mica-error);
  }
</style>
