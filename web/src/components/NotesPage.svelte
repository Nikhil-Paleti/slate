<script lang="ts">
  // Every note he keeps, from every space and topic, in one list in his own
  // order: drag a row, or press Shift with an arrow to move the highlighted
  // one. That order is the Notes page's alone (lib/notes-page.ts), so each
  // topic keeps its own. J and K move through the rows, Enter opens one.
  import { EmptyState, ListDrag, ListGroup, PageHeader, SkeletonRows, type ListMove } from 'mica';
  import { isTyping, moveSelection, plain } from '../lib/keys';
  import { moveOnNotesPage, pageNotes } from '../lib/notes-page';
  import type { Screen } from '../lib/screen.svelte';
  import RowArchive from './RowArchive.svelte';
  import TaskRow from './TaskRow.svelte';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const ui = $derived(screen.ui);
  const replica = $derived(screen.session.replica);
  const notes = $derived(pageNotes(replica.tasks.values(), replica));

  function moved(move: ListMove) {
    if (move.index === undefined) return;
    moveOnNotesPage(replica, notes, move.id, move.index);
  }

  function onkeydown(e: KeyboardEvent) {
    if (isTyping(e) || !plain(e) || e.defaultPrevented) return;
    if (ui.covered || ui.settings || ui.palette || ui.moving) return;
    if ((e.target as Element | null)?.closest?.('.mica-side-panel')) return;
    const down = e.key === 'ArrowDown' || e.key === 'j' || e.key === 'J';
    const up = e.key === 'ArrowUp' || e.key === 'k' || e.key === 'K';
    const ids = notes.map((n) => n.id);
    if (e.shiftKey && (up || down)) {
      const at = ui.selected ? ids.indexOf(ui.selected) : -1;
      const to = at + (down ? 1 : -1);
      if (at === -1 || to < 0 || to >= ids.length) return;
      moveOnNotesPage(replica, notes, ids[at]!, to);
    } else if (!e.shiftKey && (up || down)) {
      ui.highlight(moveSelection(ids, ui.selected, down ? 1 : -1));
    } else if (e.key === 'Enter' && ui.highlighted && ids.includes(ui.highlighted)) {
      ui.open = ui.highlighted;
    } else return;
    e.preventDefault();
  }
</script>

<svelte:window {onkeydown} />

<main class="notes">
  <PageHeader size="lg" title="Notes" description="Every note from your spaces and topics. Drag one, or press Shift with ↑ or ↓, to put them in your order." />

  {#if !screen.session.loaded && !notes.length}
    <SkeletonRows count={6} leading="icon" label="Loading your notes" />
  {:else if !notes.length}
    <EmptyState title="No notes yet" description="A card with no status is a note. Notes from every space and topic show up here." />
  {:else}
    <ListDrag onmove={moved}>
      <ListGroup key="notes" title="All notes" count={notes.length} collapsible={false}>
        {#each notes as task (task.id)}
          <TaskRow
            dragId={task.id}
            {task}
            selected={ui.highlighted === task.id}
            labels={screen.labelsOf(task)}
            home={screen.homeOf(task)?.name}
            checklist={screen.checklistProgressOf(task)}
            now={screen.now}
            related={screen.relatedOf(task)}
            onselect={() => (ui.selected = task.id)}
            onopen={() => (ui.open = task.id)}
            brief={phone}
          >
            {#snippet putAway()}<RowArchive {screen} {task} />{/snippet}
          </TaskRow>
        {/each}
      </ListGroup>
    </ListDrag>
  {/if}

</main>

<style>
  .notes {
    flex: 1;
    min-width: 0;
    position: relative;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
    padding-bottom: var(--mica-space-6);
  }

  .notes > :global(.mica-list-drag),
  .notes > :global(.mica-empty-state) {
    margin: 0 var(--mica-space-4);
  }
</style>
