<script lang="ts">
  // A project's or an interest's notes: open ones, then done ones folded,
  // each opening in the task editor. With none, it offers New note.
  import { keyHint } from '../lib/keyboard.svelte';
  import { Button, EmptyState, ListGroup } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import type { Task } from '../lib/types';
  import TaskRow from './TaskRow.svelte';

  let { screen, notes, name, onnew }: { screen: Screen; notes: { open: Task[]; done: Task[] }; name: string; onnew: () => void } =
    $props();
  const ui = $derived(screen.ui);
  let showDone = $state(false);
</script>

{#snippet rows(list: Task[])}
  {#each list as task (task.id)}
    <TaskRow
      {task}
      key={screen.key(task)}
      child={false}
      selected={ui.selected === task.id}
      labels={screen.labelsOf(task)}
      project={undefined}
      progress={null}
      checklist={screen.checklistProgressOf(task)}
      showSpace={false}
      mark={screen.markOf(task)}
      now={screen.now}
      onselect={() => (ui.selected = task.id)}
      onopen={() => ((ui.selected = task.id), (ui.open = task.id))}
    />
  {/each}
{/snippet}

{#if notes.open.length}
  <ListGroup title="Open" count={notes.open.length} sticky>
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
