<script module lang="ts">
  import type { ListColumn } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';

  /**
   * The list's columns on wide screens, left to right. The less a column
   * matters, the sooner it drops out as the list narrows (hideBelow, the
   * list's width in px), so a panel open beside it keeps the title readable.
   */
  export const TASK_COLUMNS: ListColumn[] = [
    { id: 'priority', width: '20px' },
    // Beside the open task's panel on a laptop the title needs this room more.
    { id: 'key', label: 'ID', width: '64px', hideBelow: 560 },
    { id: 'status', width: '20px' },
    { id: 'title', label: 'Title' },
    { id: 'timer', width: '32px' },
    { id: 'labels', label: 'Labels', width: '180px', hideBelow: 1240 },
    { id: 'project', label: 'Topic or area', width: '120px', hideBelow: 800 },
    // A 36px bar, an 8px gap and a count up to "12/14".
    { id: 'subtasks', label: 'Subtasks', width: '88px', hideBelow: 900 },
    { id: 'checklist', label: 'Checklist', width: '88px', hideBelow: 1000 },
    // Text only, up to "16h 30m / 12h" in a badge.
    { id: 'time', label: 'Tracked', width: '112px', hideBelow: 1040 },
    { id: 'due', label: 'Due', width: '80px', align: 'end' },
    // Last, away from where a press opens the task. Beside a docked panel
    // there's no room; the panel has its own.
    { id: 'archive', width: '32px', hideBelow: 680 },
  ];

  /** Columns that can drop out of a view where no row has anything in them. */
  export const OPTIONAL_COLUMNS = new Set(['labels', 'project', 'subtasks', 'checklist', 'time']);

  /** TASK_COLUMNS less the optional ones no row in the view fills. */
  export function taskColumns(filled: ReadonlySet<string>): ListColumn[] {
    return TASK_COLUMNS.filter((c) => !OPTIONAL_COLUMNS.has(c.id) || filled.has(c.id));
  }

  /**
   * The columns these rows fill: one that would be empty on every row is left
   * out, so the title gets its room. `project` is false where every row's
   * topic or area already shows (a topic's page, or groups by topic).
   */
  export function rowColumns(
    screen: Screen,
    rows: Iterable<{ task: Task; child?: boolean }>,
    project: boolean,
  ): ListColumn[] {
    const filled = new Set<string>();
    for (const { task, child } of rows) {
      if (!child && project && screen.homeOf(task)) filled.add('project');
      if (!child && screen.labelsOf(task).length) filled.add('labels');
      if (screen.progressOf(task)) filled.add('subtasks');
      if (screen.checklistProgressOf(task)) filled.add('checklist');
      if (task.estimate !== null || screen.timeOf(task) || screen.timerOn(task.id) !== null) filled.add('time');
    }
    return taskColumns(filled);
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  import {
    ColumnRow,
    ListRow,
    ParentLine,
    PriorityIcon,
    ProgressCount,
    StatusIcon,
    TimerToggle,
    TreeRow,
  } from 'mica';
  import type { TaskTime } from '../lib/time';
  import type { Label } from '../lib/types';
  import { clockLabel, dueLabel, isClosed, type Progress } from '../lib/view';
  import ChecklistCount from './ChecklistCount.svelte';
  import LabelChips from './LabelChips.svelte';
  import TimeBadge from './TimeBadge.svelte';

  let {
    task,
    key,
    rowKey,
    copy = false,
    child,
    selected,
    labels,
    home,
    progress,
    checklist,
    time = null,
    running = false,
    ontimer,
    showSpace,
    now,
    tree = false,
    expanded,
    ontoggle,
    onparent,
    parent = null,
    onopenparent,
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
    key: string;
    /** Its name in the list, where a task can have two rows; marked data-row. */
    rowKey?: string;
    /** A parent named again over its closed subtasks: a quiet label that opens the task. Its own row has the rest. */
    copy?: boolean;
    child: boolean;
    selected: boolean;
    labels: Label[];
    /** Its topic, or its area with no topic. Left out where every row's is the same. */
    home: string | undefined;
    progress: Progress | null;
    /** Ticked and total checklist items, if the task has a checklist. */
    checklist: Progress | null;
    /** Tracked time, with subtasks added. */
    time?: TaskTime | null;
    /** Whether its timer runs. */
    running?: boolean;
    /** Starts (true) or stops (false) its timer; draws a play button when given. */
    ontimer?: (start: boolean) => void;
    /** Shown in All, where the key alone doesn't say which space. */
    showSpace: boolean;
    now: Date;
    /** A row in a tree of parents and subtasks; `child` rows sit one level in. */
    tree?: boolean;
    /** Whether a parent's subtasks show. Leave out for a row without any. */
    expanded?: boolean;
    ontoggle?: (expanded: boolean) => void;
    /** Left on a subtask's row: go to its parent. */
    onparent?: () => void;
    /** The parent of a subtask shown away from it. */
    parent?: { key: string; title: string } | null;
    onopenparent?: () => void;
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

  const due = $derived(dueLabel(task, now));

  /**
   * The row folding or unfolding, passed up through the bound `expanded`.
   */
  function fold(next: boolean | undefined) {
    if (next !== undefined) ontoggle?.(next);
  }

  function open() {
    onselect();
    onopen();
  }
</script>

{#snippet lead()}
  {#if day}
    <StatusIcon status={task.status} priority={task.priority} />
  {:else}
    <PriorityIcon priority={task.priority} />
    <span class="key" class:spaced={showSpace}>{key}</span>
    <StatusIcon status={task.status} />
  {/if}
{/snippet}

{#snippet under()}
  {#if parent}<ParentLine tag={parent.key} title={parent.title} onclick={onopenparent} />{/if}
{/snippet}

<!-- A day's row: the title, and under it when, what and where. -->
{#snippet dayLine()}
  {#if parent}<ParentLine tag={parent.key} title={parent.title} onclick={onopenparent} />{/if}
  <span class="meta">
    {#if at}<span class="at">{clockLabel(at)}</span>{/if}
    {#if due}<span class="when" class:urgent={due.urgent} title={task.due ?? undefined}>{due.text}</span>{/if}
    <span class="key">{key}</span>
    {#if home}<span class="place">{home}</span>{/if}
    {#if labels.length}<LabelChips {labels} />{/if}
  </span>
{/snippet}

{#snippet timer()}
  {#if ontimer && !copy}<TimerToggle reveal {running} label="Timer for {key}" onchange={ontimer} />{/if}
{/snippet}

{#snippet tail()}
  {#if brief}
    <!-- No time here: a running timer has its own bar above the tab bar, and the meter would squeeze the title out. -->
    <!-- Only with a date: an empty due cell would hold 64px the title could use. -->
    {#if at}<span class="at">{clockLabel(at)}</span>{/if}
    {#if !child && !copy && due}<span class="due" class:urgent={due.urgent} title={task.due ?? undefined}>{due.text}</span>{/if}
  {:else}
  {@render timer()}
  {#if progress}<span class="extra"><ProgressCount value={progress.done} max={progress.total} label="Subtasks of {key}" /></span>{/if}
  {#if !copy}
  {#if checklist}<span class="extra"><ChecklistCount progress={checklist} /></span>{/if}
  <span class="tracked"><TimeBadge compact {time} {running} estimate={task.estimate} label="Time on {key}" /></span>
  {#if !child}
    {#if labels.length}<span class="labels"><LabelChips {labels} /></span>{/if}
    {#if home}<span class="project">{home}</span>{/if}
    <span class="due" class:urgent={due?.urgent} title={task.due ?? undefined}>{due?.text ?? ''}</span>
  {/if}
  {#if putAway}<span class="extra">{@render putAway()}</span>{/if}
  {/if}
  {/if}
{/snippet}

{#snippet cell(column: ListColumn)}
  {#if column.id === 'priority'}<PriorityIcon priority={task.priority} />
  {:else if column.id === 'key'}<span class="key">{key}</span>
  {:else if column.id === 'status'}<StatusIcon status={task.status} />
  {:else if column.id === 'title'}{task.title || 'Untitled'}
  {:else if column.id === 'subtasks'}{#if progress}<ProgressCount
        value={progress.done}
        max={progress.total}
        label="Subtasks of {key}"
      />{/if}
  {:else if copy}
    <!-- The parent's own row has the rest. -->
  {:else if column.id === 'timer'}{@render timer()}
  {:else if column.id === 'archive'}{@render putAway?.()}
  {:else if column.id === 'checklist'}{#if checklist}<ChecklistCount progress={checklist} />{/if}
  {:else if column.id === 'time'}<TimeBadge compact {time} {running} estimate={task.estimate} label="Time on {key}" />
  {:else if child}
    <!-- Subtasks share their parent's labels, project and due line. -->
  {:else if column.id === 'labels'}{#if labels.length}<LabelChips {labels} />{/if}
  {:else if column.id === 'project'}{#if home}<span class="project">{home}</span>{/if}
  {:else if column.id === 'due'}<span class="due" class:urgent={due?.urgent} title={task.due ?? undefined}>{due?.text ?? ''}</span>
  {/if}
{/snippet}

{#if columns}
  <ColumnRow
    class="mica-reveal-scope"
    {cell}
    depth={tree && child ? 1 : 0}
    bind:expanded={() => (tree ? expanded : undefined), fold}
    toggleLabel="{copy ? 'Closed subtasks' : 'Subtasks'} of {key}"
    {onparent}
    data-task={copy ? undefined : task.id}
    data-row={rowKey}
    {dragId}
    {selected}
    current={selected}
    muted={copy || isClosed(task)}
    onclick={open}
    description={parent ? under : undefined}
  />
{:else if tree}
  <TreeRow
    class="mica-reveal-scope"
    depth={child ? 1 : 0}
    bind:expanded={() => expanded, fold}
    toggleLabel="{copy ? 'Closed subtasks' : 'Subtasks'} of {key}"
    {onparent}
    data-task={copy ? undefined : task.id}
    data-row={rowKey}
    {dragId}
    {selected}
    current={selected}
    muted={copy || isClosed(task)}
    onclick={open}
    leading={lead}
    end={tail}
    description={parent ? under : undefined}
  >
    {task.title || 'Untitled'}
  </TreeRow>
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
    description={day ? dayLine : parent ? under : undefined}
    draggable={ondragstart ? 'true' : undefined}
    {ondragstart}
  >
    {task.title || 'Untitled'}
  </ListRow>
{/if}

<style>
  .key {
    width: 58px;
    color: var(--mica-on-surface-variant);
    font: var(--mica-weight-medium) var(--mica-font-size-xs) / 1 var(--mica-font-mono);
    letter-spacing: 0;
    white-space: nowrap;
  }

  .key.spaced {
    width: 64px;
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
    .project {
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

  .project {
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

  /* As tall as a label chip, so a row with labels is no taller than one without. */
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--mica-space-1) var(--mica-space-3);
    min-width: 0;
    min-height: var(--mica-chip-sm);
  }

  .meta .key {
    width: auto;
  }

  .due.urgent,
  .when.urgent {
    color: var(--overdue);
    font-weight: var(--mica-weight-medium);
  }

  @media (max-width: 900px) {
    .project,
    .labels {
      display: none;
    }
  }
</style>
