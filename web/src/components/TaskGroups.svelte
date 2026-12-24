<script lang="ts">
  // A page's tasks and notes under their group headings, lined up in columns on wide
  // screens: the list of the Inbox, a topic and a space.
  import { Icon, ListColumns, ListGroup, PriorityIcon, StatusIcon, media } from 'mica';
  import type { Snippet } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import { isTyping, plain } from '../lib/keys';
  import type { Screen } from '../lib/screen.svelte';
  import type { Topic, Task } from '../lib/types';
  import type { ListRow as Row } from '../lib/view';
  import RowArchive from './RowArchive.svelte';
  import TaskRow, { rowColumns } from './TaskRow.svelte';
  import { titleOf } from '../lib/names';
  import { planDays } from '../lib/plan';
  import { askPlan } from '../lib/planning.svelte';

  let {
    screen,
    phone = false,
    home,
    topicActions,
  }: {
    screen: Screen;
    phone?: boolean;
    /** Whether each row says which topic or space it is in. */
    home: boolean;
    /** At the end of a topic's heading, when they group by topic. */
    topicActions?: Snippet<[Topic]>;
  } = $props();
  const ui = $derived(screen.ui);
  const wide = new MediaQuery(media('xl'));
  const columns = $derived(wide.current && !phone);
  const shownColumns = $derived(rowColumns(screen, screen.groups.flatMap((g) => g.rows), home));

  /** Done and canceled start folded; the rest start open. */
  let unfolded = $state<Record<string, boolean>>({});
  const isOpen = (key: string) => unfolded[key] ?? !(key === 'done' || key === 'canceled');

  const shownHome = (task: Task) => (home ? screen.homeOf(task)?.name : undefined);

  function openTask(id: string) {
    ui.selected = id;
    ui.open = id;
  }

  /** Left on a subtask's row: select the row it's under and move focus there. */
  function toParent({ task, under }: Row) {
    if (!task.parent_id || !under) return;
    ui.highlight(task.parent_id, under);
    document.querySelector<HTMLElement>(`[data-row="${CSS.escape(under)}"] .open`)?.focus();
  }

  /** Left and Right fold the highlighted row's subtasks, as they do on a focused row. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    if (e.defaultPrevented || e.shiftKey || !plain(e) || isTyping(e)) return;
    if (ui.open || ui.palette || ui.settings) return;
    if (screen.foldSelected(e.key)) e.preventDefault();
  }
</script>

<svelte:window {onkeydown} />

{#snippet groups()}
  {#each screen.groups as group (group.key)}
    <ListGroup
      key={group.key}
      title={group.name}
      count={group.count}
      sticky
      bind:collapsed={() => !isOpen(group.key), (folded) => (unfolded[group.key] = !folded)}
    >
      {#snippet icon()}
        {#if group.status}<StatusIcon status={group.status} label="" />{:else if group.note}<Icon name="note" size="lg" />{/if}
        {#if group.priority !== undefined}<PriorityIcon priority={group.priority} label="" />{/if}
      {/snippet}
      {#snippet actions()}
        {#if group.topic}{@render topicActions?.(group.topic)}{/if}
      {/snippet}
      {#each group.rows as row (row.key)}
        {@const parent = row.away ? screen.parentOf(row.task) : undefined}
        <TaskRow
          dragId={row.copy ? undefined : row.task.id}
          rowKey={row.key}
          copy={row.copy}
          task={row.task}
          child={row.child}
          selected={screen.highlightedRow === row.key}
          labels={screen.labelsOf(row.task)}
          home={shownHome(row.task)}
          progress={screen.progressOf(row.task)}
          checklist={screen.checklistProgressOf(row.task)}
          time={screen.timeOf(row.task)}
          planned={planDays(row.task, screen.session.replica.tasks)}
          onplan={() => askPlan(row.task)}
          now={screen.now}
          tree={ui.subtasks === 'nested'}
          expanded={row.kids ? screen.isOpen(row.key) : undefined}
          ontoggle={(open) => screen.fold(row.key, !open)}
          onparent={() => toParent(row)}
          parent={parent ? titleOf(parent) : null}
          onopenparent={() => parent && openTask(parent.id)}
          blockers={phone || row.copy ? [] : screen.blockersOf(row.task)}
          onopenblocker={(task) => openTask(task.id)}
          related={screen.relatedOf(row.task)}
          onselect={() => ui.selectRow(row.task.id, row.key)}
          onopen={() => (ui.open = row.task.id)}
          brief={phone}
          {columns}
        >
          {#snippet putAway()}<RowArchive {screen} task={row.task} />{/snippet}
        </TaskRow>
      {/each}
      {#if group.topic && !group.count}<p class="empty">Nothing open.</p>{/if}
    </ListGroup>
  {/each}
{/snippet}

{#if columns && screen.groups.length}
  <ListColumns columns={shownColumns}>{@render groups()}</ListColumns>
{:else}
  {@render groups()}
{/if}

<style>
  .empty {
    margin: 0;
    padding: var(--mica-space-1) var(--mica-space-4);
    color: var(--mica-on-surface-variant);
  }
</style>
