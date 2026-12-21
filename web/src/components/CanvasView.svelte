<script lang="ts">
  // A project's or an interest's canvas: its tasks and notes as cards on a
  // plane, beside a tray of the ones homed here that aren't on it yet. Drag
  // a card (or Shift and the arrows) to move it, drag one from the tray to
  // place it, resize a note by its handles, and Delete takes the selected
  // cards off the canvas. Double-click or Enter opens one.
  import { Button, EmptyState, Icon, ListGroup, ListRow, StatusIcon } from 'mica';
  import { CanvasItem, CanvasSurface, type CanvasMove, type CanvasPoint, type CanvasRect } from 'mica/canvas';
  import { untrack } from 'svelte';
  import {
    CARD,
    canvasId,
    cardsOn,
    moveCards,
    place,
    resizeCard,
    unplace,
    unplacedFor,
    type Home,
  } from '../lib/canvas';
  import { isTyping, plain } from '../lib/keys';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Task } from '../lib/types';
  import CanvasCard from './CanvasCard.svelte';

  let { screen, home, name }: { screen: Screen; home: Home; name: string } = $props();
  const r = $derived(screen.session.replica);
  const ui = $derived(screen.ui);
  const canvas = $derived(canvasId(home.id));
  const cards = $derived(cardsOn(r, canvas));
  const waiting = $derived(unplacedFor(r, home, new Set(cards.map((c) => c.task.id))));

  let surface = $state<ReturnType<typeof CanvasSurface> | null>(null);
  let x = $state(0);
  let y = $state(0);
  let scale = $state(1);
  let selected = $state<string[]>([]);

  // One card picked is the task the rest of the app acts on (S, P, T, the panel).
  $effect(() => {
    const one = selected.length === 1 ? selected[0]! : null;
    untrack(() => {
      if (one && ui.selected !== one) ui.selected = one;
    });
  });
  // And a task picked elsewhere, like one just made beside a card, is picked here too.
  $effect(() => {
    const picked = ui.selected;
    untrack(() => {
      if (picked && !selected.includes(picked) && cards.some((c) => c.task.id === picked)) selected = [picked];
    });
  });

  /** The name of the project or interest a task lives in, when that's not this canvas's. */
  function livesIn(task: Task): string | null {
    if (home.kind === 'project' ? task.project_id === home.id : task.interest_id === home.id && !task.project_id) {
      return null;
    }
    if (task.project_id) return r.projects.get(task.project_id)?.name ?? null;
    if (task.interest_id) return r.interests.get(task.interest_id)?.name ?? null;
    return null;
  }

  function open(id: string) {
    ui.selected = id;
    ui.open = id;
  }

  function onmove(moves: CanvasMove[]) {
    moveCards(r, canvas, moves);
  }

  function onresize(id: string, box: CanvasRect) {
    resizeCard(r, canvas, id, { x: box.x, y: box.y, w: box.width, h: box.height });
  }

  /** A task from the tray, dropped on the canvas: centred where it landed, on the grid. */
  const TRAY_TYPE = 'application/x-slate-task';
  function ondropat(at: CanvasPoint, event: DragEvent) {
    const id = event.dataTransfer?.getData(TRAY_TYPE);
    if (!id || !r.tasks.get(id)) return;
    const snap = (n: number) => Math.round(n / 16) * 16;
    place(r, home, id, { x: snap(at.x - CARD.w / 2), y: snap(at.y - CARD.h / 2), w: CARD.w, h: 0 });
    selected = [id];
  }
  const canDrop = (event: DragEvent) => event.dataTransfer?.types.includes(TRAY_TYPE) ?? false;

  function drag(event: DragEvent, task: Task) {
    event.dataTransfer?.setData(TRAY_TYPE, task.id);
    event.dataTransfer?.setData('text/plain', screen.key(task));
    if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move';
  }

  function placeOne(task: Task) {
    place(r, home, task.id);
    selected = [task.id];
  }

  function placeAll() {
    for (const t of waiting) place(r, home, t.id);
    queueMicrotask(() => surface?.fit());
  }

  /** Tab beside a card starts a new one next to it, linked to it, of the same kind. */
  function besideOne(id: string) {
    ui.addTo = { beside: { home, id } };
    const task = r.tasks.get(id);
    ui.addingNote = !!task && isNote(task);
    ui.adding = '';
  }

  /** Delete or Backspace takes the selected cards off the canvas, with Undo; Tab adds one beside. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Delete' && e.key !== 'Backspace' && e.key !== 'Tab') return;
    if (!selected.length || !plain(e) || isTyping(e) || ui.open) return;
    if (!(e.target as Element | null)?.closest?.('.canvas')) return;
    if (e.key === 'Tab') {
      if (selected.length !== 1 || e.shiftKey) return;
      e.preventDefault();
      return besideOne(selected[0]!);
    }
    const ids = [...selected];
    const putBack = unplace(r, canvas, ids);
    selected = [];
    ui.toast = {
      text: ids.length === 1 ? `Took ${screen.key(r.tasks.get(ids[0]!)!)} off the canvas` : `Took ${ids.length} cards off the canvas`,
      undo: putBack,
    };
    e.preventDefault();
  }

  const percent = $derived(`${Math.round(scale * 100)}%`);
</script>

<div class="canvas" role="presentation" {onkeydown}>
  <div class="plane">
    <CanvasSurface
      bind:this={surface}
      label="{name} canvas"
      bind:x
      bind:y
      bind:scale
      bind:selected
      {onmove}
      {onresize}
      {ondropat}
      {canDrop}
      fitOnMount
    >
      {#each cards as card (card.task.id)}
        <CanvasItem
          id={card.task.id}
          label={card.task.title || 'Untitled'}
          x={card.rect.x}
          y={card.rect.y}
          width={card.rect.w}
          height={card.rect.h || undefined}
          resizable={isNote(card.task)}
          minWidth={160}
          minHeight={64}
          onopen={open}
        >
          {#snippet children(state)}
            <CanvasCard
              {screen}
              task={card.task}
              detail={state.detail}
              selected={state.selected}
              livesIn={livesIn(card.task)}
            />
          {/snippet}
        </CanvasItem>
      {/each}
      {#snippet overlay()}
        <div class="zoom">
          <Button size="sm" variant="ghost" label="Zoom out" onclick={() => surface?.zoomTo(scale / 1.25)}>
            {#snippet icon()}<Icon name="minus" size="sm" />{/snippet}
          </Button>
          <Button size="sm" variant="ghost" onclick={() => surface?.zoomTo(1)}>{percent}</Button>
          <Button size="sm" variant="ghost" label="Zoom in" onclick={() => surface?.zoomTo(scale * 1.25)}>
            {#snippet icon()}<Icon name="plus" size="sm" />{/snippet}
          </Button>
          <Button size="sm" variant="ghost" onclick={() => surface?.fit()}>Fit</Button>
        </div>
      {/snippet}
    </CanvasSurface>
    {#if !cards.length}
      <div class="empty">
        <EmptyState
          title="Nothing on the canvas yet"
          description={waiting.length
            ? 'Drag a task or note from the side onto the canvas, or place them all.'
            : `Tasks and notes you add to ${name} wait at the side until you place them.`}
        >
          {#snippet action()}
            {#if waiting.length}<Button variant="primary" onclick={placeAll}>Place all</Button>{/if}
          {/snippet}
        </EmptyState>
      </div>
    {/if}
  </div>
  {#if waiting.length}
    <aside class="tray" aria-label="Not on the canvas">
      <ListGroup title="Not on the canvas" count={waiting.length} collapsible={false}>
        {#snippet actions()}<Button size="sm" variant="ghost" onclick={placeAll}>Place all</Button>{/snippet}
        {#each waiting as task (task.id)}
          <ListRow
            size="sm"
            draggable="true"
            ondragstart={(e: DragEvent) => drag(e, task)}
            onclick={() => placeOne(task)}
          >
            {#snippet leading()}
              {#if isNote(task)}<Icon name="note" size="sm" />{:else}<StatusIcon status={task.status} />{/if}
            {/snippet}
            {task.title || 'Untitled'}
            {#snippet end()}<span class="key">{screen.key(task)}</span>{/snippet}
          </ListRow>
        {/each}
      </ListGroup>
    </aside>
  {/if}
</div>

<style>
  .canvas {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  .plane {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
  }

  .plane > :global(*:first-child) {
    flex: 1;
  }

  .zoom {
    position: absolute;
    right: var(--mica-space-3);
    bottom: var(--mica-space-3);
    display: flex;
    gap: var(--mica-space-1);
  }

  .empty {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    pointer-events: none;
  }

  .empty :global(button) {
    pointer-events: auto;
  }

  .tray {
    width: 280px;
    flex: none;
    overflow-y: auto;
    border-left: 1px solid var(--mica-line);
  }

  .key {
    font-family: var(--mica-font-mono);
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-3);
  }
</style>
