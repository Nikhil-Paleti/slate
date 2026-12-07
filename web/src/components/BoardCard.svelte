<script lang="ts">
  // What goes on a board card; mica's Board draws the card around it.
  import { Badge, ProgressCount, StatusIcon } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import type { Issue } from '../lib/types';
  import { dueLabel } from '../lib/view';
  import AgentMark from './AgentMark.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import TimeBadge from './TimeBadge.svelte';

  let {
    screen,
    issue,
    onopen,
  }: {
    screen: Screen;
    issue: Issue;
    /** Opens the issue: a tap on touch screens, where the board doesn't drag. */
    onopen: () => void;
  } = $props();

  const key = $derived(screen.key(issue));
  const due = $derived(dueLabel(issue, screen.now));
  const progress = $derived(screen.progressOf(issue));
  const checklist = $derived(screen.checklistProgressOf(issue));
  const mark = $derived(screen.markOf(issue));
  const project = $derived(screen.project ? undefined : screen.projectOf(issue));

  /**
   * Marks mica's card with data-issue, which the app scrolls into view, and
   * opens it on a tap: the board leaves touch to scrolling.
   */
  function hook(node: HTMLElement) {
    const card = node.closest<HTMLElement>('[data-card]');
    if (!card) return;
    card.dataset.issue = issue.id;
    let touch = false;
    const down = (e: PointerEvent) => (touch = e.pointerType === 'touch');
    const click = (e: MouseEvent) => {
      if (touch && !(e.target as Element).closest('button, a, input')) onopen();
      touch = false;
    };
    card.addEventListener('pointerdown', down);
    card.addEventListener('click', click);
    return () => {
      card.removeEventListener('pointerdown', down);
      card.removeEventListener('click', click);
      delete card.dataset.issue;
    };
  }
</script>

<span class="top" {@attach hook}>
  <StatusIcon status={issue.status} />
  <span class="key">{key}</span>
  {#if mark}<span class="agent"><AgentMark edit={mark} now={screen.now.getTime()} /></span>{/if}
</span>
<span class="title">{issue.title || 'Untitled'}</span>
<span class="meta">
  {#each screen.labelsOf(issue) as label (label.id)}<Badge color={label.color || 'gray'} size="sm">{label.name}</Badge>{/each}
  {#if checklist}<ChecklistCount progress={checklist} />{/if}
  <TimeBadge time={screen.timeOf(issue)} running={screen.running?.issue_id === issue.id} />
  {#if project}<span>{project.name}</span>{/if}
  {#if due}<span class:urgent={due.urgent}>{due.text}</span>{/if}
</span>
{#if progress}
  <ProgressCount done={progress.done} total={progress.total} label="Sub-issues of {key}" format="long" width="fill" />
{/if}

<style>
  .top {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .key {
    color: var(--mica-text-2);
    font: var(--mica-weight-medium) var(--mica-font-size-xs) / 1 var(--mica-font-mono);
  }

  .agent {
    margin-left: auto;
  }

  .title {
    font-weight: var(--mica-weight-medium);
    overflow-wrap: anywhere;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--mica-text-2);
    font: var(--mica-type-small);
  }

  .meta:empty {
    display: none;
  }

  .urgent {
    color: var(--overdue);
    font-weight: var(--mica-weight-medium);
  }
</style>
