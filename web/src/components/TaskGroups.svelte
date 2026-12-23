<script lang="ts">
  // A page's tasks under their group headings, lined up in columns on wide
  // screens: the list of the Inbox, a topic and an area.
  import { ListColumns, ListGroup, PriorityIcon, StatusIcon, media } from 'mica';
  import type { Snippet } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import { isTyping, plain } from '../lib/keys';
  import type { Screen } from '../lib/screen.svelte';
  import { toggleTimer } from '../lib/time';
  import type { Project, Task } from '../lib/types';
  import type { ListRow as Row } from '../lib/view';
  import RowArchive from './RowArchive.svelte';
  import TaskRow, { rowColumns } from './TaskRow.svelte';

  let {
    screen,
    phone = false,
    home,
    topicActions,
  }: {
    screen: Screen;
    phone?: boolean;
    /** Whether each row says which topic or area it is in. */
    home: boolean;
    /** At the end of a topic's heading, when they group by topic. */
    topicActions?: Snippet<[Project]>;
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
    ui.selectRow(task.parent_id, under);
    document.querySelector<HTMLElement>(`[data-row="${CSS.escape(under)}"] .open`)?.focus();
  }

  /** Left and Right fold the selected row's subtasks, as they do on a focused row. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    if (e.defaultPrevented || e.shiftKey || !plain(e) || isTyping(e)) return;
    if (ui.open || ui.palette || ui.adding !== null || ui.settings) return;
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
        {#if group.status}<StatusIcon status={group.status} label="" />{/if}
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
          key={screen.key(row.task)}
          child={row.child}
          selected={screen.selectedRow === row.key}
          labels={screen.labelsOf(row.task)}
          home={shownHome(row.task)}
          progress={screen.progressOf(row.task)}
          checklist={screen.checklistProgressOf(row.task)}
          time={screen.timeOf(row.task)}
          running={screen.timerOn(row.task.id) !== null}
          ontimer={() => toggleTimer(screen.session.replica, row.task.id, screen.session.replica.clock.now())}
          showSpace={screen.space === 'all'}
          now={screen.now}
          tree={ui.subtasks === 'nested'}
          expanded={row.kids ? screen.isOpen(row.key) : undefined}
          ontoggle={(open) => screen.fold(row.key, !open)}
          onparent={() => toParent(row)}
          parent={parent ? { key: screen.key(parent), title: parent.title || 'Untitled' } : null}
          onopenparent={() => parent && openTask(parent.id)}
          onselect={() => ui.selectRow(row.task.id, row.key)}
          onopen={() => (ui.open = row.task.id)}
          brief={phone}
          {columns}
        >
          {#snippet putAway()}<RowArchive {screen} task={row.task} />{/snippet}
        </TaskRow>
      {/each}
      {#if group.topic && !group.count}<p class="empty">No open tasks.</p>{/if}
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
