<script lang="ts">
  import { Badge, ListRow, ParentLine, PriorityIcon, ProgressCount, StatusIcon, TreeRow } from 'mica';
  import type { AgentEdit } from '../lib/persist';
  import type { TaskTime } from '../lib/time';
  import type { Task, Label, Project } from '../lib/types';
  import { dueLabel, isClosed, type Progress } from '../lib/view';
  import AgentMark from './AgentMark.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import TimeBadge from './TimeBadge.svelte';

  let {
    task,
    key,
    child,
    selected,
    labels,
    project,
    progress,
    checklist,
    time = null,
    running = false,
    mark,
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
  }: {
    task: Task;
    key: string;
    child: boolean;
    selected: boolean;
    labels: Label[];
    project: Project | undefined;
    progress: Progress | null;
    /** Ticked and total checklist items, if the task has a checklist. */
    checklist: Progress | null;
    /** Tracked time, with subtasks added. */
    time?: TaskTime | null;
    /** Whether its timer runs. */
    running?: boolean;
    mark: AgentEdit | undefined;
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
  } = $props();

  const due = $derived(dueLabel(task, now));

  function open() {
    onselect();
    onopen();
  }
</script>

{#snippet lead()}
  <PriorityIcon priority={task.priority} />
  <span class="key" class:spaced={showSpace}>{key}</span>
  <StatusIcon status={task.status} />
{/snippet}

{#snippet under()}
  {#if parent}<ParentLine tag={parent.key} title={parent.title} onclick={onopenparent} />{/if}
{/snippet}

{#snippet tail()}
  {#if mark}<AgentMark edit={mark} now={now.getTime()} />{/if}
  {#if progress}<ProgressCount done={progress.done} total={progress.total} label="Subtasks of {key}" />{/if}
  {#if checklist}<ChecklistCount progress={checklist} />{/if}
  <TimeBadge {time} {running} />
  {#if !child}
    {#if labels.length}
      <span class="labels">
        {#each labels as label (label.id)}<Badge color={label.color || 'gray'} size="sm">{label.name}</Badge>{/each}
      </span>
    {/if}
    {#if project}<span class="project">{project.name}</span>{/if}
    <span class="due" class:urgent={due?.urgent}>{due?.text ?? ''}</span>
  {/if}
{/snippet}

{#if tree}
  <TreeRow
    depth={child ? 1 : 0}
    {expanded}
    toggleLabel="Subtasks of {key}"
    {ontoggle}
    {onparent}
    size={child ? 'sm' : 'md'}
    data-task={task.id}
    {selected}
    muted={isClosed(task)}
    onclick={open}
    leading={lead}
    end={tail}
    description={parent ? under : undefined}
  >
    {task.title || 'Untitled'}
  </TreeRow>
{:else}
  <ListRow
    data-task={task.id}
    {selected}
    muted={isClosed(task)}
    onclick={open}
    leading={lead}
    end={tail}
    description={parent ? under : undefined}
  >
    {task.title || 'Untitled'}
  </ListRow>
{/if}

<style>
  .key {
    width: 58px;
    color: var(--mica-text-2);
    font: var(--mica-weight-medium) var(--mica-font-size-xs) / 1 var(--mica-font-mono);
    white-space: nowrap;
  }

  .key.spaced {
    width: 64px;
  }

  .labels {
    display: flex;
    gap: var(--mica-space-1);
  }

  .project {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .due {
    width: 64px;
    text-align: right;
  }

  .due.urgent {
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
