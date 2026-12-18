<script lang="ts">
  // A project's or an interest's notes: the ones in use, then done ones folded,
  // each opening in the task editor. A note's row is its title, a note mark
  // and "Edited" with the day it last changed, with none of a task's priority, ID or
  // status. With none, it offers New note.
  import { keyHint } from '../lib/keyboard.svelte';
  import { Button, EmptyState, Icon, ListGroup, ListRow } from 'mica';
  import { dayLabel, isClosed } from '../lib/view';
  import AgentMark from './AgentMark.svelte';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';

  let { screen, notes, name, onnew }: { screen: Screen; notes: { open: Task[]; done: Task[] }; name: string; onnew: () => void } =
    $props();
  const ui = $derived(screen.ui);
  let showDone = $state(false);
</script>

{#snippet rows(list: Task[])}
  {#each list as task (task.id)}
    {@const mark = screen.markOf(task)}
    <ListRow
      selected={ui.selected === task.id}
      muted={isClosed(task)}
      onclick={() => ((ui.selected = task.id), (ui.open = task.id))}
    >
      {#snippet leading()}<Icon name="note" size="sm" />{/snippet}
      <span class="title">{task.title || 'Untitled'}</span>
      {#snippet end()}
        {#if mark}<AgentMark edit={mark} now={screen.now.getTime()} />{/if}
        <span class="day">Edited {dayLabel(task.updated, screen.now)}</span>
      {/snippet}
    </ListRow>
  {/each}
{/snippet}

{#if notes.open.length}
  <!-- A note isn't work to finish, so the ones in use are just Notes; Done holds the ones put away. -->
  <ListGroup title="Notes" count={notes.open.length} sticky>
    {@render rows(notes.open)}
  </ListGroup>
{/if}
{#if notes.done.length}
  <ListGroup title="Done" count={notes.done.length} sticky bind:collapsed={() => !showDone, (folded) => (showDone = !folded)}>
    {@render rows(notes.done)}
  </ListGroup>
{/if}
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
    font: var(--mica-type-caption);
    color: var(--mica-text-2);
    white-space: nowrap;
  }
</style>
