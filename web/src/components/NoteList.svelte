<script lang="ts">
  // A project's or an interest's notes: the ones in use, an interest's under
  // the project each is in, then done ones folded, each opening in the task editor. A note's row is its title, a note mark
  // and "Edited" with the day it last changed, with none of a task's priority, ID or
  // status. With none, it offers New note. Drag a note to change its group's
  // order, or into Done to put it away.
  import { keyHint } from '../lib/keyboard.svelte';
  import { Button, EmptyState, Icon, ListDrag, ListGroup, ListRow, type ListMove } from 'mica';
  import type { Snippet } from 'svelte';
  import { dropNote, noteGroupKey } from '../lib/actions';
  import { withPicked } from '../lib/filters';
  import { dayLabel, isClosed, type NoteGroup } from '../lib/view';
  import type { Screen } from '../lib/screen.svelte';
  import type { Project, Task } from '../lib/types';
  import RowArchive from './RowArchive.svelte';

  let {
    screen,
    groups: given,
    done,
    name,
    onnew,
    topicActions,
  }: {
    screen: Screen;
    groups: NoteGroup[];
    done: Task[];
    name: string;
    onnew: () => void;
    /** At the end of a project's heading. */
    topicActions?: Snippet<[Project]>;
  } = $props();
  const ui = $derived(screen.ui);
  const groups = $derived(given.filter((g) => g.notes.length));
  /** Notes sit under their projects' names here, so the rest say they have none. */
  const byTopic = $derived(groups.some((g) => g.project));
  let showDone = $state(false);

  /** A note dropped somewhere new: its place among its group's others, and Done or not. */
  function moved({ id, to, index }: ListMove) {
    const r = screen.session.replica;
    const note = r.tasks.get(id);
    if (note && to && dropNote(r, given, done, note, to, index)) ui.selected = id;
  }
</script>

{#snippet rows(list: Task[], topics = false)}
  {#each list as task (task.id)}
    {@const topic = topics ? screen.projectOf(task) : undefined}
    {#snippet home()}{topic?.name}{/snippet}
    <ListRow
      class="mica-reveal-scope"
      data-task={task.id}
      dragId={task.id}
      selected={ui.selected === task.id}
      muted={isClosed(task)}
      onclick={() => ((ui.selected = task.id), (ui.open = task.id))}
      description={topic ? home : undefined}
    >
      {#snippet leading()}<Icon name="note" size="lg" />{/snippet}
      <span class="title">{task.title || 'Untitled'}</span>
      {#snippet end()}
        <span class="day">Edited {dayLabel(task.updated, screen.now)}</span>
        <RowArchive {screen} {task} />
      {/snippet}
    </ListRow>
  {/each}
{/snippet}

<ListDrag onmove={moved}>
  {#each groups as g (noteGroupKey(g.project?.id))}
    <!-- A note isn't work to finish, so the ones in use are just Notes; Done holds the ones put away. -->
    <ListGroup key={noteGroupKey(g.project?.id)} title={g.project?.name ?? (byTopic ? 'No topic' : 'Notes')} count={g.notes.length} sticky>
      {#snippet actions()}
        {#if g.project}{@render topicActions?.(g.project)}{/if}
      {/snippet}
      {@render rows(g.notes)}
    </ListGroup>
  {/each}
  {#if done.length}
    <ListGroup
      key="done"
      title="Done"
      count={done.length}
      sticky
      bind:collapsed={() => !showDone, (folded) => (showDone = !folded)}
    >
      {@render rows(done, !!topicActions)}
    </ListGroup>
  {/if}
</ListDrag>
{#if !groups.length && !done.length && screen.pageNotes.length}
  <EmptyState title="No notes match" description="The filter that is on hides every note here.">
    {#snippet action()}<Button onclick={() => screen.filter(withPicked(screen.filters, 'label', []))}>Clear filter</Button>{/snippet}
  </EmptyState>
{:else if !groups.length && !done.length}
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
