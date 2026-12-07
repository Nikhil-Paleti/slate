<script lang="ts">
  // The board: a column per priority (or status), open issues as cards.
  // mica's Board does the dragging and Shift with the arrow keys; this
  // turns a move into the issue's new priority or status and place.
  import { Board, Button, EmptyState, PriorityIcon, StatusIcon, type BoardColumn } from 'mica';
  import { moveCard } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import type { Issue } from '../lib/types';
  import type { Column } from '../lib/view';
  import BoardCard from './BoardCard.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);

  const columns = $derived<BoardColumn<Issue>[]>(
    screen.columns.map((col) => ({ key: col.key, title: col.name, items: col.issues })),
  );
  const columnOf = (key: string): Column | undefined => screen.columns.find((c) => c.key === key);

  function move(issue: Issue, to: string, index: number) {
    const col = columnOf(to);
    if (!col) return;
    moveCard(screen.session.replica, col, issue, index);
    ui.selected = issue.id;
  }

  function open(issue: Issue) {
    ui.selected = issue.id;
    ui.open = issue.id;
  }

  /** Opens quick-add with this column's status or priority (and the project being looked at). */
  function addIn(key: string) {
    const col = columnOf(key);
    ui.addTo = col?.status ? { status: col.status } : col?.priority !== undefined ? { priority: col.priority } : null;
    ui.adding = '';
  }
</script>

{#snippet plus()}
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
    <path d="M12 5v14M5 12h14" />
  </svg>
{/snippet}

<Board
  {columns}
  id={(issue) => issue.id}
  onmove={move}
  onopen={open}
  selected={ui.selected ?? undefined}
  dropText={(column) => `Drop to set ${column.title}`}
  label="Issues by {ui.groupBy}"
>
  {#snippet columnIcon(column)}
    {@const col = columnOf(column.key)}
    {#if col?.status}<StatusIcon status={col.status} label="" />{/if}
    {#if col?.priority !== undefined}<PriorityIcon priority={col.priority} label="" />{/if}
  {/snippet}
  {#snippet columnAction(column)}
    <Button variant="ghost" size="sm" label="New issue in {column.title}" onclick={() => addIn(column.key)}>
      {#snippet icon()}{@render plus()}{/snippet}
    </Button>
  {/snippet}
  {#snippet empty(column)}
    <EmptyState variant="inline" title="No issues">
      {#snippet action()}
        <Button variant="ghost" size="sm" onclick={() => addIn(column.key)}>
          {#snippet icon()}{@render plus()}{/snippet}
          New issue
        </Button>
      {/snippet}
    </EmptyState>
  {/snippet}
  {#snippet card(issue)}
    <BoardCard {screen} {issue} onopen={() => open(issue)} onopenparent={open} />
  {/snippet}
</Board>
