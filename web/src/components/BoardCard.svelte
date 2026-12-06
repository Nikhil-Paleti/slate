<script lang="ts">
  import type { Screen } from '../lib/screen.svelte';
  import type { Issue } from '../lib/types';
  import { dueLabel } from '../lib/view';
  import ChecklistCount from './ChecklistCount.svelte';
  import LabelChip from './LabelChip.svelte';
  import TimeBadge from './TimeBadge.svelte';
  import Sparkle from './icons/Sparkle.svelte';
  import StatusIcon from './icons/StatusIcon.svelte';

  let {
    screen,
    issue,
    selected,
    dragging,
    ondown,
    onopen,
  }: {
    screen: Screen;
    issue: Issue;
    selected: boolean;
    /** Set while this card is being dragged: how far it has moved. */
    dragging: { dx: number; dy: number } | null;
    ondown: (e: PointerEvent) => void;
    onopen: () => void;
  } = $props();

  const due = $derived(dueLabel(issue, screen.now));
  const progress = $derived(screen.progressOf(issue));
  const checklist = $derived(screen.checklistProgressOf(issue));
  const mark = $derived(screen.markOf(issue));
  const project = $derived(screen.project ? undefined : screen.projectOf(issue));
  /** How the last press came: the mouse drags, a tap opens. */
  let pointer = '';
</script>

<button
  type="button"
  class="card"
  class:selected
  class:lifted={dragging}
  data-card={issue.id}
  data-issue={issue.id}
  style:transform={dragging ? `translate(${dragging.dx}px, ${dragging.dy}px) rotate(1.5deg)` : null}
  onpointerdown={(e) => {
    pointer = e.pointerType;
    ondown(e);
  }}
  onclick={() => {
    if (pointer !== 'mouse' && pointer !== 'pen') onopen();
    pointer = '';
  }}
  onkeydown={(e) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      onopen();
    }
  }}
>
  <span class="top">
    <StatusIcon status={issue.status} />
    <span class="id mono">{screen.key(issue)}</span>
    {#if mark}<span class="agent"><Sparkle size={11} />{mark.agent}</span>{/if}
  </span>
  <span class="title">{issue.title || 'Untitled'}</span>
  <span class="meta">
    {#each screen.labelsOf(issue) as label (label.id)}<LabelChip {label} />{/each}
    {#if progress}<span class="sub">{progress.done}/{progress.total}</span>{/if}
    {#if checklist}<ChecklistCount progress={checklist} />{/if}
    <TimeBadge time={screen.timeOf(issue)} running={screen.running?.issue_id === issue.id} />
    {#if project}<span>{project.name}</span>{/if}
    {#if due}<span class:urgent={due.urgent}>{due.text}</span>{/if}
  </span>
</button>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 7px;
    width: 100%;
    padding: 10px 11px;
    border-radius: 11px;
    background: var(--mica-raised);
    box-shadow: inset 0 0 0 1px var(--mica-line);
    text-align: left;
    cursor: grab;
    transition: box-shadow var(--mica-duration-fast) var(--mica-ease);
  }

  .card.selected {
    box-shadow:
      inset 0 0 0 1px var(--mica-line),
      0 0 0 2px var(--mica-accent-soft);
  }

  .card.lifted {
    position: relative;
    z-index: 10;
    cursor: grabbing;
    box-shadow: var(--mica-shadow);
    pointer-events: none;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 7px;
  }

  .id {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--mica-text-2);
  }

  .agent {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 11px;
    color: var(--agent);
  }

  .title {
    font-size: var(--mica-font-size-md);
    font-weight: 500;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    font-size: 12px;
    color: var(--mica-text-2);
  }

  .meta:empty {
    display: none;
  }

  .sub {
    color: var(--mica-accent);
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--mica-gray-3);
  }

  .urgent {
    color: var(--overdue);
    font-weight: 500;
  }
</style>
