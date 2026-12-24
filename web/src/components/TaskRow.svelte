<script module lang="ts">
  import type { ListColumn } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Task } from '../lib/types';

  /**
   * The list's columns on wide screens, left to right. The less a column
   * matters, the sooner it drops out as the list narrows (hideBelow, the
   * list's width in px), so a panel open beside it keeps the title readable.
   */
  export const TASK_COLUMNS: ListColumn[] = [
    { id: 'priority', width: '20px' },
    { id: 'status', width: '20px' },
    { id: 'title', label: 'Title' },
    { id: 'labels', label: 'Labels', width: '180px', hideBelow: 1240 },
    { id: 'topic', label: 'Topic or space', width: '120px', hideBelow: 800 },
    // A 36px bar, an 8px gap and a count up to "12/14".
    { id: 'checklist', label: 'Checklist', width: '88px', hideBelow: 1000 },
    // The tasks it's related to, done of all, drawn as the checklist is.
    { id: 'related', label: 'Related', width: '88px', hideBelow: 1000 },
    // Text only, up to "16h 30m / 12h" in a badge.
    { id: 'time', label: 'Time', width: '112px', hideBelow: 720 },
    // Room for "Dec 30 – Jan 2" and the Plan it button.
    { id: 'day', label: 'Day', width: '104px' },
    { id: 'due', label: 'Due', width: '80px', align: 'end' },
    // Last, away from where a press opens the task. Beside a docked panel
    // there's no room; the panel has its own.
    { id: 'archive', width: '32px', hideBelow: 680 },
  ];

  /** Columns that can drop out of a view where no row has anything in them. */
  export const OPTIONAL_COLUMNS = new Set(['labels', 'topic', 'checklist', 'related', 'time', 'day']);

  /** TASK_COLUMNS less the optional ones no row in the view fills. */
  export function taskColumns(filled: ReadonlySet<string>): ListColumn[] {
    return TASK_COLUMNS.filter((c) => !OPTIONAL_COLUMNS.has(c.id) || filled.has(c.id));
  }

  /**
   * The columns these rows fill: one that would be empty on every row is left
   * out, so the title gets its room. `topic` is false where every row's
   * topic or space already shows (a topic's page, or groups by topic).
   */
  export function rowColumns(
    screen: Screen,
    tasks: Iterable<Task>,
    topic: boolean,
  ): ListColumn[] {
    const filled = new Set<string>();
    for (const task of tasks) {
      if (topic && screen.homeOf(task)) filled.add('topic');
      if (screen.labelsOf(task).length) filled.add('labels');
      if (screen.checklistProgressOf(task)) filled.add('checklist');
      if (screen.relatedOf(task)) filled.add('related');
      if (!isNote(task)) filled.add('day');
      if (!isNote(task) && (task.estimate !== null || screen.timeOf(task))) filled.add('time');
    }
    return taskColumns(filled);
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Button, ColumnRow, Icon, ListRow, PriorityIcon } from 'mica';
  import type { Label } from '../lib/types';
  import { titleOf } from '../lib/names';
  import { needsPlan, planSpan } from '../lib/plan';
  import { isRepeating, missedText, repeatText } from '../lib/repeat';
  import { clockLabel, dueLabel, isClosed, planLabel, spanLabel, type Progress } from '../lib/view';
  import BlockedLine from './BlockedLine.svelte';
  import CardIcon from './CardIcon.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import LabelChips from './LabelChips.svelte';
  import RelatedCount from './RelatedCount.svelte';
  import TimeBadge from './TimeBadge.svelte';

  let {
    task,
    selected,
    labels,
    home,
    checklist,
    time = null,
    onplan,
    now,
    blockers = [],
    onopenblocker,
    related = null,
    onselect,
    onopen,
    columns = false,
    brief = false,
    at = null,
    day = false,
    ondragstart,
    dragId,
    putAway,
  }: {
    task: Task;
    selected: boolean;
    labels: Label[];
    /** Its topic, or its space with no topic. Left out where every row's is the same. */
    home: string | undefined;
    /** Ticked and total checklist items, if the task has a checklist. */
    checklist: Progress | null;
    /** Tracked time, in ms. */
    time?: number | null;
    /** Asks for the estimate and the day of a task that has no plan. */
    onplan?: () => void;
    now: Date;
    /** The open tasks in its way, named under the title. */
    blockers?: readonly Task[];
    onopenblocker?: (task: Task) => void;
    /** Related tasks done of all, from two up. */
    related?: Progress | null;
    onselect: () => void;
    onopen: () => void;
    /** Lined up in TASK_COLUMNS, inside a mica ListColumns (wide screens). */
    columns?: boolean;
    /** Phones: the due date beside the title, and the rest left to the editor. */
    brief?: boolean;
    /** The time it's planned for (HH:MM), shown on the day's own lists. */
    at?: string | null;
    /** On a day's list (Today, Upcoming): the status ring takes the priority's color in place of the priority bars. */
    day?: boolean;
    /** Makes a plain row draggable, as onto the calendar; it sets what the drag carries. */
    ondragstart?: (event: DragEvent) => void;
    /** Lets a ListDrag move the row, into another group or place. */
    dragId?: string;
    /** Its archive button, if it has one. */
    putAway?: Snippet;
  } = $props();

  const name = $derived(titleOf(task));
  const note = $derived(isNote(task));
  const planned = $derived(planSpan(task));
  const due = $derived(note ? null : dueLabel(task, now));
  const on = $derived(note ? null : planLabel(task, planned, now));
  const missed = $derived(missedText(task));
  const several = $derived(!!planned && planned.to > planned.from);

  function open() {
    onselect();
    onopen();
  }
</script>

<!-- When he means to do it, or a way to say so. -->
{#snippet plan()}
  {#if onplan && needsPlan(task)}
    <Button
      variant="ghost"
      size="sm"
      onclick={(e: MouseEvent) => {
        // Not a press on the row, which would open it.
        e.stopPropagation();
        onplan();
      }}>Plan it</Button>
  {:else if on}<span class:urgent={on.urgent} title={planned && (several ? `${planned.from} to ${planned.to}` : planned.from)}>{at && columns ? clockLabel(at) : on.text}</span>{/if}
{/snippet}

{#snippet lead()}
  {#if day}
    <CardIcon {task} priority />
  {:else}
    {#if note}<span class="gap"></span>{:else}<PriorityIcon priority={task.priority} />{/if}
    <CardIcon {task} />
  {/if}
{/snippet}

{#snippet title()}
  {#if isRepeating(task)}<span class="repeats"><span class="name">{name}</span><Icon name="repeat" size="sm" label={repeatText(task.repeats)} /></span>{:else}{name}{/if}
{/snippet}

{#snippet inTheWay()}
  {#if blockers.length}<BlockedLine {blockers} onopen={(task) => onopenblocker?.(task)} />{/if}
{/snippet}

<!-- Under the title: what's in its way, or the turn it took the place of. -->
{#snippet under()}
  {#if blockers.length}{@render inTheWay()}{:else}{missed}{/if}
{/snippet}

<!-- A day's row: the title, and under it when, what and where. -->
{#snippet dayLine()}
  {@render inTheWay()}
  <span class="meta">
    {#if at}<span class="at">{clockLabel(at)}</span>{/if}
    {#if missed}<span class="when">{missed}</span>{/if}
    {#if planned && several}<span class="when">{spanLabel(planned)}</span>{/if}
    {#if due}<span class="when" class:urgent={due.urgent} title={task.due ?? undefined}>{due.text}</span>{/if}
    {#if home}<span class="place">{home}</span>{/if}
    {#if labels.length}<LabelChips {labels} />{/if}
  </span>
{/snippet}

{#snippet tail()}
  {#if brief}
    <!-- No time here: it would squeeze the title out. -->
    <!-- Only with a date: an empty due cell would hold 64px the title could use. -->
    {#if at}<span class="at">{clockLabel(at)}</span>{/if}
    {#if due}<span class="due" class:urgent={due.urgent} title={task.due ?? undefined}>{due.text}</span>{/if}
  {:else}
  {#if checklist}<span class="extra"><ChecklistCount progress={checklist} /></span>{/if}
  {#if related}<span class="extra"><RelatedCount progress={related} /></span>{/if}
  {#if !note}<span class="tracked"><TimeBadge compact {time} estimate={task.estimate} label="Time on {name}" /></span>{/if}
  {#if labels.length}<span class="labels"><LabelChips {labels} /></span>{/if}
  {#if home}<span class="topic">{home}</span>{/if}
  <span class="day">{@render plan()}</span>
  <span class="due" class:urgent={due?.urgent} title={task.due ?? undefined}>{due?.text ?? ''}</span>
  {#if putAway}<span class="extra">{@render putAway()}</span>{/if}
  {/if}
{/snippet}

{#snippet cell(column: ListColumn)}
  {#if column.id === 'priority'}{#if !note}<PriorityIcon priority={task.priority} />{/if}
  {:else if column.id === 'status'}<CardIcon {task} />
  {:else if column.id === 'title'}{@render title()}
  {:else if column.id === 'archive'}{@render putAway?.()}
  {:else if column.id === 'checklist'}{#if checklist}<ChecklistCount progress={checklist} />{/if}
  {:else if column.id === 'related'}{#if related}<RelatedCount progress={related} />{/if}
  {:else if column.id === 'time' && note}<!-- A note takes no time. -->
  {:else if column.id === 'time'}<TimeBadge compact {time} estimate={task.estimate} label="Time on {name}" />
  {:else if column.id === 'labels'}{#if labels.length}<LabelChips {labels} />{/if}
  {:else if column.id === 'topic'}{#if home}<span class="topic">{home}</span>{/if}
  {:else if column.id === 'day'}{@render plan()}
  {:else if column.id === 'due'}<span class="due" class:urgent={due?.urgent} title={task.due ?? undefined}>{due?.text ?? ''}</span>
  {/if}
{/snippet}

{#if columns}
  <ColumnRow
    class="mica-reveal-scope"
    {cell}
    data-task={task.id}
    {dragId}
    {selected}
    current={selected}
    muted={isClosed(task)}
    onclick={open}
    description={blockers.length || missed ? under : undefined}
  />
{:else}
  <ListRow
    class="mica-reveal-scope"
    data-task={task.id}
    {dragId}
    {selected}
    current={selected}
    muted={isClosed(task)}
    onclick={open}
    leading={lead}
    end={day ? undefined : tail}
    description={day ? dayLine : blockers.length || missed ? under : undefined}
    draggable={ondragstart ? 'true' : undefined}
    {ondragstart}
  >
    {@render title()}
  </ListRow>
{/if}

<style>
  /* Where a task has its priority, so titles line up. */
  .gap {
    flex: none;
    width: var(--mica-icon-lg);
  }

  /* A long title is cut short before its icon is. */
  .repeats {
    display: inline-flex;
    align-items: center;
    gap: var(--mica-space-2);
    max-width: 100%;
  }

  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .labels {
    display: flex;
    min-width: 0;
    max-width: 180px;
  }

  /* Only a name for what a narrow list leaves out. */
  .extra,
  .tracked {
    display: contents;
  }

  /* As the columns do: what matters least drops out first as the list, their
     container, narrows, so the title keeps its room. */
  @container task-list (max-width: 899.98px) {
    .labels {
      display: none;
    }
  }

  @container task-list (max-width: 799.98px) {
    .topic {
      display: none;
    }
  }

  @container task-list (max-width: 679.98px) {
    .extra {
      display: none;
    }
  }

  @container task-list (max-width: 479.98px) {
    .tracked {
      display: none;
    }
  }

  .topic {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .at {
    color: var(--mica-on-surface-variant);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .due {
    min-width: 64px;
    text-align: right;
  }

  .day {
    min-width: 64px;
  }

  /* As tall as a label chip, so a row with labels is no taller than one without. */
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-1) var(--mica-space-3);
    min-width: 0;
    min-height: var(--mica-chip-sm);
  }

  .urgent {
    color: var(--overdue);
    font-weight: var(--mica-weight-medium);
  }

  @media (max-width: 900px) {
    .topic,
    .labels {
      display: none;
    }
  }
</style>
