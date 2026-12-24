<script lang="ts">
  // The board: a column per priority (or status), open tasks as cards.
  // mica's Board does the dragging and Shift with the arrow keys; this
  // turns a move into the task's new priority or status and place.
  import { Board, Button, EmptyState, Icon, PriorityIcon, StatusIcon, type BoardColumn } from 'mica';
  import { dropCard } from '../lib/planning.svelte';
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
    dropCard(screen, col, task, index);
    // Shift and an arrow leave a highlighted card highlighted.
    if (ui.selected !== task.id) ui.selected = task.id;
  }

  function open(task: Task) {
    ui.selected = task.id;
    ui.open = task.id;
  }

  /** Opens a new card with this column's status or priority (and the topic being looked at). */
  function addIn(key: string) {
    const col = columnOf(key);
    ui.addTo = col?.status ? { status: col.status } : col?.priority !== undefined ? { priority: col.priority } : null;
    ui.adding = '';
  }
</script>

{#snippet plus()}<Icon name="plus" />{/snippet}

<!-- Columns sized to the board's width (see .board), at least 224px so
     five priority columns fit beside the task panel on a laptop. -->
<div class="board" style:--columns={columns.length}>
  <Board
    {columns}
    id={(task) => task.id}
    onmove={move}
    onopen={open}
    selected={ui.highlighted ?? undefined}
    labels={{ drop: (title) => `Drop to set ${title}` }}
    label="Cards by {screen.groupBy === 'priority' ? 'priority' : 'status'}"
  >
    {#snippet columnIcon(column)}
      {@const col = columnOf(column.key)}
      {#if col?.status}<StatusIcon status={col.status} label="" />{:else if col?.note}<Icon name="note" size="lg" />{/if}
      {#if col?.priority !== undefined}<PriorityIcon priority={col.priority} label="" />{/if}
    {/snippet}
    {#snippet columnAction(column)}
      <Button variant="ghost" size="sm" label="New card in {column.title}" onclick={() => addIn(column.key)}>
        {#snippet icon()}{@render plus()}{/snippet}
      </Button>
    {/snippet}
    {#snippet empty(column)}
      <EmptyState variant="inline" title="No cards">
        {#snippet action()}
          <Button variant="ghost" size="sm" onclick={() => addIn(column.key)}>
            {#snippet icon()}{@render plus()}{/snippet}
            New card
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
  /*
   * The columns share the board's width, from 224px (five fit beside the
   * open task on a laptop) to 420px, so a few columns fill a wide window
   * instead of huddling at its left. 24px is mica's board padding, 12px its gap.
   */
  .board {
    display: flex;
    flex: 1;
    min-width: 0;
    min-height: 0;
    container-type: inline-size;
    --mica-board-column-width: clamp(224px, calc((100cqw - 24px - (var(--columns) - 1) * 12px) / var(--columns)), 420px);
  }
</style>
