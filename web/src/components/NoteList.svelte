<script lang="ts">
  // A project's or an interest's notes: the ones in use, then done ones folded,
  // each opening in the task editor. A note's row is its title, a note mark
  // and "Edited" with the day it last changed, with none of a task's priority, ID or
  // status. With none, it offers New note. Drag a note to change the order,
  // or into Done to put it away.
  import { keyHint } from '../lib/keyboard.svelte';
  import { Button, EmptyState, Icon, ListDrag, ListGroup, ListRow, type ListMove } from 'mica';
  import { moveNote } from '../lib/actions';
  import { dayLabel, isClosed } from '../lib/view';
  import AgentMark from './AgentMark.svelte';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import RowArchive from './RowArchive.svelte';

  let { screen, notes, name, onnew }: { screen: Screen; notes: { open: Task[]; done: Task[] }; name: string; onnew: () => void } =
    $props();
  const ui = $derived(screen.ui);
  let showDone = $state(false);

  /** A note dropped somewhere new: its place among the others, and Done or not. */
  function moved({ id, to, index }: ListMove) {
    const r = screen.session.replica;
    const note = r.tasks.get(id);
    if (!note || (to !== 'open' && to !== 'done')) return;
    ui.selected = id;
    moveNote(r, notes, note, to, index);
  }
</script>

{#snippet rows(list: Task[])}
  {#each list as task (task.id)}
    {@const mark = screen.markOf(task)}
    <ListRow
      class="mica-reveal-scope"
      data-task={task.id}
      dragId={task.id}
      selected={ui.selected === task.id}
      muted={isClosed(task)}
      onclick={() => ((ui.selected = task.id), (ui.open = task.id))}
    >
      {#snippet leading()}<Icon name="note" size="lg" />{/snippet}
      <span class="title">{task.title || 'Untitled'}</span>
      {#snippet end()}
        {#if mark}<AgentMark edit={mark} now={screen.now.getTime()} />{/if}
        <span class="day">Edited {dayLabel(task.updated, screen.now)}</span>
        <RowArchive {screen} {task} />
      {/snippet}
    </ListRow>
  {/each}
{/snippet}

<ListDrag onmove={moved}>
  {#if notes.open.length}
    <!-- A note isn't work to finish, so the ones in use are just Notes; Done holds the ones put away. -->
    <ListGroup key="open" title="Notes" count={notes.open.length} sticky>
      {@render rows(notes.open)}
    </ListGroup>
  {/if}
  {#if notes.done.length}
    <ListGroup
      key="done"
      title="Done"
      count={notes.done.length}
      sticky
      bind:collapsed={() => !showDone, (folded) => (showDone = !folded)}
    >
      {@render rows(notes.done)}
    </ListGroup>
  {/if}
</ListDrag>
{#if !notes.open.length && !notes.done.length}
  <EmptyState title="No notes yet" description={`Notes about ${name}, like a link or an idea, show up here.`}>
    {#snippet action()}<Button variant="primary" shortcut={keyHint('C')} onclick={onnew}>New note</Button>{/snippet}
  </EmptyState>
{/if}

<style>
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .day {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
    /* Last in the row, so it stays put when Archive shows beside it. */
    order: 1;
  }
</style>
