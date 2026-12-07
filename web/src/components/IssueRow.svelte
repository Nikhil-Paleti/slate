<script lang="ts">
  import { Badge, ListRow, PriorityIcon, ProgressCount, StatusIcon } from 'mica';
  import type { AgentEdit } from '../lib/persist';
  import type { IssueTime } from '../lib/time';
  import type { Issue, Label, Project } from '../lib/types';
  import { dueLabel, isClosed, type Progress } from '../lib/view';
  import AgentMark from './AgentMark.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import TimeBadge from './TimeBadge.svelte';

  let {
    issue,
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
    onselect,
    onopen,
  }: {
    issue: Issue;
    key: string;
    child: boolean;
    selected: boolean;
    labels: Label[];
    project: Project | undefined;
    progress: Progress | null;
    /** Ticked and total checklist items, if the issue has a checklist. */
    checklist: Progress | null;
    /** Tracked time, with sub-issues added. */
    time?: IssueTime | null;
    /** Whether its timer runs. */
    running?: boolean;
    mark: AgentEdit | undefined;
    /** Shown in All, where the key alone doesn't say which space. */
    showSpace: boolean;
    now: Date;
    onselect: () => void;
    onopen: () => void;
  } = $props();

  const due = $derived(dueLabel(issue, now));

  /** ListRow takes no data attributes, so the row is marked from inside: the app finds rows by data-issue. */
  function markRow(id: string) {
    return (node: HTMLElement) => {
      const row = node.closest('li');
      row?.setAttribute('data-issue', id);
      return () => row?.removeAttribute('data-issue');
    };
  }
</script>

<ListRow
  class={child ? 'issue-child' : ''}
  {selected}
  muted={isClosed(issue)}
  onclick={() => {
    onselect();
    onopen();
  }}
>
  {#snippet leading()}
    <PriorityIcon priority={issue.priority} />
    <span class="key" class:spaced={showSpace}>{key}</span>
    <StatusIcon status={issue.status} />
  {/snippet}
  <span {@attach markRow(issue.id)}>{issue.title || 'Untitled'}</span>
  {#snippet end()}
    {#if mark}<AgentMark edit={mark} now={now.getTime()} />{/if}
    {#if progress}<ProgressCount done={progress.done} total={progress.total} label="Sub-issues of {key}" />{/if}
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
</ListRow>

<style>
  :global(li.list-row.issue-child) {
    padding-left: 44px;
  }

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
