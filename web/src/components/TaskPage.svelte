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
  import { Badge, Button, Icon, PageHeader, StatusIcon } from 'mica';
  import { untrack } from 'svelte';
  import { taskArchived } from '../lib/archive';
  import type { Screen } from '../lib/screen.svelte';
  import { titleOf } from '../lib/names';
  import { isNote, type Task } from '../lib/types';
  import ArchiveButton from './ArchiveButton.svelte';
  import CardMenu from './CardMenu.svelte';
  import TaskBody from './TaskBody.svelte';

  let {
    screen,
    task,
    place,
    onstep,
    phone = false,
  }: {
    screen: Screen;
    task: Task;
    /** Null hides next and previous, for a task that isn't on the page behind. */
    place: Place | null;
    /** To the next task on the page behind, or the previous one. */
    onstep: (by: 1 | -1) => void;
    /** On a phone, where the details open over the text from the bottom. */
    phone?: boolean;
  } = $props();
  const ui = $derived(screen.ui);
  // Each save makes the task a new object, and what's done as one opens isn't for that.
  const id = $derived(task.id);
  /** A new card, while it's being written. */
  const fresh = $derived(screen.newCard?.id === task.id ? screen.newCard : null);
  /** There's nothing to archive, copy or delete in a new card until something is in it. */
  const made = $derived(!fresh || fresh.made);
  /** What it is, where a screen reader or the bar names it. */
  const kind = $derived(fresh ? `New ${fresh.kind}` : isNote(task) ? 'Note' : 'Task');
  /** Where it is, beside that: its topic, or for a new card the space it goes right in. */
  const home = $derived(screen.topicOf(task) ?? (fresh && task.space_id ? screen.session.replica.spaces.get(task.space_id) : undefined));
  /** Archived itself or with its parent, topic or space. */
  const archived = $derived(taskArchived(task, screen.session.replica));
  let body: HTMLElement | undefined = $state();
  let page: HTMLElement | undefined = $state();
  /** Whether its title has scrolled out of sight, so the bar says it. */
  let named = $state(false);
  $effect(() => {
    void id;
    const title = body?.querySelector('.title');
    if (!page || !title || typeof IntersectionObserver === 'undefined') return;
    // Out of sight is behind the bar, which stays over the top of the page.
    const bar = page.querySelector('.bar')?.getBoundingClientRect().height ?? 0;
    const watch = new IntersectionObserver(
      ([entry]) => (named = !!entry && !entry.isIntersecting && entry.boundingClientRect.top < (entry.rootBounds?.top ?? 0)),
      { root: page, rootMargin: `-${Math.round(bar)}px 0px 0px 0px` },
    );
    watch.observe(title);
    return () => {
      watch.disconnect();
      named = false;
    };
  });

  // Focus comes in with each task, on its text, or a new one's title: the screen reader names it and the keys scroll it.
  $effect(() => {
    void id;
    if (page) page.scrollTop = 0;
    body?.querySelector<HTMLElement>(untrack(() => fresh) ? '.title textarea' : '.text')?.focus({ preventScroll: true });
  });
</script>

<section class="task-page" aria-label={fresh ? kind : `${kind}: ${titleOf(task)}`} bind:this={page} data-mica-page>
  <PageHeader
    class="bar"
    sticky
    back={() => ui.back()}
    title={named ? titleOf(task) : home ? `${kind} · ${home.name}` : kind}
  >
    {#snippet icon()}{#if task.status}<StatusIcon status={task.status} />{:else}<Icon name="note" size="lg" />{/if}{/snippet}
    {#snippet actions()}
      {#if archived}<Badge color="gray" variant="soft">Archived</Badge>{/if}
      <!-- A phone's bar has no room for it beside the title: it's in the menu there. -->
      {#if !phone && made}<ArchiveButton {screen} {task} />{/if}
      {#if place}
        <span class="at">{place.at} of {place.of}</span>
        <Button variant="ghost" label="Previous" title="Previous (K)" disabled={place.at <= 1} onclick={() => onstep(-1)}>
          {#snippet icon()}<Icon name="chevron-left" />{/snippet}
        </Button>
        <Button variant="ghost" label="Next" title="Next (J)" disabled={place.at >= place.of} onclick={() => onstep(1)}>
          {#snippet icon()}<Icon name="chevron-right" />{/snippet}
        </Button>
      {/if}
      {#if !phone}
        <Button variant="ghost" label={ui.detailsHidden ? 'Show details' : 'Hide details'} title="{ui.detailsHidden ? 'Show' : 'Hide'} details (])" aria-pressed={!ui.detailsHidden} onclick={() => ui.toggleDetails()}>
          {#snippet icon()}<Icon name="sidebar" />{/snippet}
        </Button>
      {/if}
      {#if made}<CardMenu {screen} {task} size="md" onclose={(also) => ui.back(also)} />{/if}
    {/snippet}
  </PageHeader>
  <!-- Each task starts at its top, with nothing half typed from the last one. -->
  {#key task.id}
    <TaskBody {screen} {task} page {phone} bind:ref={body} />
  {/key}
</section>

<style>
  /* All of it scrolls as one under the bar, which mica fills once it does. TaskBody
     lays itself out by this size, not the window's: the sidebar takes some. */
  .task-page {
    position: absolute;
    /* Keep clear of the notch, status bar and home bar on iPad and iPhone. */
    inset: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) 0;
    overflow-y: auto;
    container: task-page / size;
  }

  .at {
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    font-variant-numeric: tabular-nums;
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
  }

  /* On a phone the topic's name needs the room more than the count does. */
  @media (max-width: 599px) {
    .at {
      display: none;
    }
  }
</style>
