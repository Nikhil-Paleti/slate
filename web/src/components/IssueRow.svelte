<script lang="ts">
  import type { AgentEdit } from '../lib/persist';
  import type { IssueTime } from '../lib/time';
  import type { Issue, Label, Project } from '../lib/types';
  import { dueLabel, isClosed, type Progress } from '../lib/view';
  import AgentMark from './AgentMark.svelte';
  import ChecklistCount from './ChecklistCount.svelte';
  import LabelChip from './LabelChip.svelte';
  import TimeBadge from './TimeBadge.svelte';
  import PriorityIcon from './icons/PriorityIcon.svelte';
  import StatusIcon from './icons/StatusIcon.svelte';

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
</script>

<button
  type="button"
  class="row"
  class:child
  class:selected
  class:closed={isClosed(issue)}
  data-issue={issue.id}
  aria-current={selected ? 'true' : undefined}
  onclick={() => {
    onselect();
    onopen();
  }}
>
  <PriorityIcon priority={issue.priority} />
  <span class="id mono" class:spaced={showSpace}>{key}</span>
  <StatusIcon status={issue.status} />
  <span class="title">{issue.title || 'Untitled'}</span>
  {#if mark}<AgentMark edit={mark} now={now.getTime()} />{/if}
  {#if progress}<span class="sub">{progress.done}/{progress.total}</span>{/if}
  {#if checklist}<ChecklistCount progress={checklist} />{/if}
  <TimeBadge {time} {running} />
  {#if !child}
    {#each labels as label (label.id)}<LabelChip {label} />{/each}
    {#if project}<span class="meta project">{project.name}</span>{/if}
    <span class="meta due" class:urgent={due?.urgent}>{due?.text ?? ''}</span>
  {/if}
</button>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: var(--gap);
    width: 100%;
    height: var(--row-height);
    padding: 0 16px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text);
    color: var(--ink);
    white-space: nowrap;
    text-align: left;
    transition: background var(--fast) var(--ease);
  }

  .row:hover {
    background: var(--fill);
  }

  .row.selected {
    background: var(--sel);
  }

  .row:focus-visible {
    outline-offset: -2px;
  }

  .child {
    padding-left: 44px;
  }

  .id {
    font-size: 11.5px;
    font-weight: 500;
    color: var(--sub);
    width: 58px;
    flex: none;
  }

  .id.spaced {
    width: 64px;
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .closed .title {
    color: var(--sub);
  }

  .closed.child .title {
    text-decoration: line-through;
  }

  .sub {
    font-size: 11.5px;
    color: var(--blue);
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--fill);
  }

  .meta {
    font-size: 12px;
    color: var(--sub);
  }

  .project {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .due {
    width: 64px;
    text-align: right;
    flex: none;
  }

  .due.urgent {
    color: var(--overdue);
    font-weight: 500;
  }

  @media (max-width: 900px) {
    .project,
    .row :global(.chip) {
      display: none;
    }
  }
</style>
