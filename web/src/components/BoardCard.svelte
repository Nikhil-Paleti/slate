<script lang="ts">
  // What goes on a board card; mica's Board draws the card around it.
  import { Badge, Icon, PriorityIcon } from 'mica';
  import { THEME } from '../lib/color';
  import { isRepeating, missedText, repeatText } from '../lib/repeat';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Task } from '../lib/types';
  import { dueLabel, firstLine } from '../lib/view';
  import BlockedLine from './BlockedLine.svelte';
  import CardIcon from './CardIcon.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import RelatedCount from './RelatedCount.svelte';
  import RowArchive from './RowArchive.svelte';
  import TimeBadge from './TimeBadge.svelte';
  import { titleOf } from '../lib/names';

  let {
    screen,
    task,
    onopen,
  }: {
    screen: Screen;
    task: Task;
    /** Opens the task in its way. */
    onopen: (task: Task) => void;
  } = $props();

  const name = $derived(titleOf(task));
  const note = $derived(isNote(task));
  const due = $derived(note ? null : dueLabel(task, screen.now));
  const related = $derived(screen.relatedOf(task));
  const blockers = $derived(screen.blockersOf(task));
  const missed = $derived(missedText(task));
  const checklist = $derived(screen.checklistProgressOf(task));
  /** Its topic, or its space with no topic; a topic's own board leaves it out. */
  const home = $derived(screen.topic ? undefined : screen.homeOf(task));

  /** Marks mica's card with data-task, which the app scrolls into view, and lets
   * hovering it show the archive button. */
  function hook(node: HTMLElement) {
    const card = node.closest<HTMLElement>('[data-card]');
    if (!card) return;
    card.dataset.task = task.id;
    card.classList.add('mica-reveal-scope');
    return () => {
      delete card.dataset.task;
      card.classList.remove('mica-reveal-scope');
    };
  }
</script>

<span class="top" {@attach hook}>
  <!-- What its column doesn't say: the priority by status, the status by priority. -->
  {#if !note && screen.groupBy !== 'priority'}<PriorityIcon priority={task.priority} />{:else}<CardIcon {task} />{/if}
  <span class="title">{name}</span>
  <span class="end"><RowArchive {screen} {task} /></span>
</span>
{#if missed}<span class="about">{missed}</span>{/if}
{#if blockers.length}<span class="blocked"><BlockedLine {blockers} {onopen} /></span>{/if}
{#if note && firstLine(task.description)}<span class="about">{firstLine(task.description)}</span>{/if}
<span class="meta">
  {#if isRepeating(task)}<Icon name="repeat" size="sm" label={repeatText(task.repeats)} />{/if}
  {#each screen.labelsOf(task) as label (label.id)}<Badge color={label.color || 'gray'} size="sm">{label.name}</Badge>{/each}
  {#if checklist}<ChecklistCount progress={checklist} />{/if}
  {#if related}<RelatedCount progress={related} />{/if}
  {#if !note}<TimeBadge time={screen.timeOf(task)} estimate={task.estimate} label="Time on {name}" />{/if}
</span>
<!-- Topic or space and due date on a line of their own, the date at the end, so every card reads the same. -->
{#if home || due}
  <span class="foot">
    {#if home}
      <span class="topic" title={home.topic ? 'Topic' : 'Space'}>
        <Icon name={home.icon} color={THEME} />
        <span class="name">{home.name}</span>
      </span>
    {/if}
    {#if due}<span class="due" class:urgent={due.urgent} title={task.due ?? undefined}>{due.text}</span>{/if}
  </span>
{/if}

<style>
  .top {
    display: flex;
    align-items: flex-start;
    gap: var(--mica-space-2);
  }

  /* On the title's first line, without making a short card taller. */
  .end {
    flex: none;
    margin: -6px -6px -6px auto;
  }

  .title {
    min-width: 0;
    font: var(--mica-type-title-small);
    letter-spacing: var(--mica-tracking-title-small);
    overflow-wrap: anywhere;
  }

  .about {
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    overflow-wrap: anywhere;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  .meta:empty {
    display: none;
  }

  .blocked {
    display: flex;
    flex-direction: column;
  }

  .foot {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
    color: var(--mica-on-surface-variant);
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
  }

  .topic {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .due {
    flex: none;
    margin-left: auto;
  }

  .urgent {
    color: var(--overdue);
    font-weight: var(--mica-weight-medium);
  }
</style>
