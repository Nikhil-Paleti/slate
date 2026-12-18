<script lang="ts">
  // The board: a column per priority (or status), open tasks as cards.
  // mica's Board does the dragging and Shift with the arrow keys; this
  // turns a move into the task's new priority or status and place.
  import { Board, Button, EmptyState, Icon, PriorityIcon, StatusIcon, type BoardColumn } from 'mica';
  import { moveCard } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import type { Column } from '../lib/view';
  import BoardCard from './BoardCard.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);

  const columns = $derived<BoardColumn<Task>[]>(
    screen.columns.map((col) => ({ key: col.key, title: col.name, items: col.tasks })),
  );
  const columnOf = (key: string): Column | undefined => screen.columns.find((c) => c.key === key);

  function move(task: Task, to: string, index: number) {
    const col = columnOf(to);
    if (!col) return;
    moveCard(screen.session.replica, col, task, index);
    ui.selected = task.id;
  }

  function open(task: Task) {
    ui.selected = task.id;
    ui.open = task.id;
  }

  /** Opens quick-add with this column's status or priority (and the project being looked at). */
  function addIn(key: string) {
    const col = columnOf(key);
    ui.addTo = col?.status ? { status: col.status } : col?.priority !== undefined ? { priority: col.priority } : null;
    ui.adding = '';
  }
</script>

{#snippet plus()}<Icon name="plus" size="sm" />{/snippet}

<!-- Narrower columns than mica's default, so five priority columns fit
     beside the task panel on a laptop without scrolling sideways. -->
<div class="board">
  <Board
    {columns}
    id={(task) => task.id}
    onmove={move}
    onopen={open}
    selected={ui.selected ?? undefined}
    labels={{ drop: (title) => `Drop to set ${title}` }}
    label="Tasks by {ui.groupBy}"
  >
    {#snippet columnIcon(column)}
      {@const col = columnOf(column.key)}
      {#if col?.status}<StatusIcon status={col.status} label="" />{/if}
      {#if col?.priority !== undefined}<PriorityIcon priority={col.priority} label="" />{/if}
    {/snippet}
    {#snippet columnAction(column)}
      <Button variant="ghost" size="sm" label="New task in {column.title}" onclick={() => addIn(column.key)}>
        {#snippet icon()}{@render plus()}{/snippet}
      </Button>
    {/snippet}
    {#snippet empty(column)}
      <EmptyState variant="inline" title="No tasks">
        {#snippet action()}
          <Button variant="ghost" size="sm" onclick={() => addIn(column.key)}>
            {#snippet icon()}{@render plus()}{/snippet}
            New task
          </Button>
        {/snippet}
      </EmptyState>
    {/snippet}
    {#snippet card(task)}
      <BoardCard {screen} {task} onopenparent={open} />
    {/snippet}
  </Board>
</div>

<style>
  .board {
    display: contents;
    --mica-board-column-width: 224px;
  }
</style>
