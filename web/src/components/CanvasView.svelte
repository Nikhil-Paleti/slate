<script lang="ts" module>
  /**
   * Where each canvas was looked at, for while the app is open: opening a
   * task's panel beside the canvas draws it again, and it should come back
   * as it was, not fitted anew to the narrower room.
   */
  const views = new Map<string, { x: number; y: number; scale: number }>();
</script>

<script lang="ts">
  // A project's or an interest's canvas: its tasks and notes as cards on a
  // plane, beside a tray of the ones homed here that aren't on it yet. Drag
  // a card (or Shift and the arrows) to move it, drag one from the tray to
  // place it, resize a note by its handles, and Delete takes the selected
  // cards off the canvas. Double-click or Enter opens one.
  import { Button, EmptyState, Icon, ListGroup, ListRow, StatusIcon } from 'mica';
  import {
    CanvasConnector,
    CanvasItem,
    CanvasSurface,
    type CanvasLink,
    type CanvasMove,
    type CanvasPoint,
    type CanvasRect,
  } from 'mica/canvas';
  import { untrack } from 'svelte';
  import {
    CARD,
    canvasId,
    cardsOn,
    linksOn,
    moveCards,
    place,
    placeAt,
    resizeCard,
    unplace,
    unplacedFor,
    type Home,
  } from '../lib/canvas';
  import { isTyping, plain } from '../lib/keys';
  import { addLink } from '../lib/links';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Link, type Task } from '../lib/types';
  import CanvasCard from './CanvasCard.svelte';

  let { screen, home, name }: { screen: Screen; home: Home; name: string } = $props();
  const r = $derived(screen.session.replica);
  const ui = $derived(screen.ui);
  const canvas = $derived(canvasId(home.id));
  const cards = $derived(cardsOn(r, canvas));
  const lines = $derived(linksOn(r, cards));
  const waiting = $derived(unplacedFor(r, home, new Set(cards.map((c) => c.task.id))));

  let surface = $state<ReturnType<typeof CanvasSurface> | null>(null);
  const seen = untrack(() => views.get(canvasId(home.id)));
  let x = $state(seen?.x ?? 0);
  let y = $state(seen?.y ?? 0);
  let scale = $state(seen?.scale ?? 1);
  $effect(() => {
    views.set(canvas, { x, y, scale });
  });
  let selected = $state<string[]>([]);

  // One card picked is the task the rest of the app acts on (S, P, T, the panel).
  $effect(() => {
    const picked = selected.filter((id) => r.tasks.has(id));
    const one = picked.length === 1 && selected.length === 1 ? picked[0]! : null;
    untrack(() => {
      if (one && ui.selected !== one) ui.selected = one;
    });
  });
  // And a task picked elsewhere, like one just made beside a card, is picked here too.
  $effect(() => {
    const picked = ui.selected;
    untrack(() => {
      const card = picked && !selected.includes(picked) ? cards.find((c) => c.task.id === picked) : undefined;
      if (!card) return;
      selected = [card.task.id];
      surface?.reveal({ x: card.rect.x, y: card.rect.y, width: card.rect.w, height: card.rect.h || CARD.h });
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
    placeAt(r, home, id, at);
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

  /**
   * Tab beside a card starts a new one next to it, linked to it, of the same
   * kind; so does a line drawn out of a card onto the ground, there.
   */
  function besideOne(id: string, at?: CanvasPoint) {
    ui.addTo = { beside: { home, id, at } };
    const task = r.tasks.get(id);
    ui.addingNote = !!task && isNote(task);
    ui.adding = '';
  }

  /** Tab on a card adds one beside it. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Tab' || e.shiftKey || selected.length !== 1 || !r.tasks.has(selected[0]!)) return;
    if (!plain(e) || isTyping(e) || ui.open) return;
    if (!(e.target as Element | null)?.closest?.('.canvas')) return;
    e.preventDefault();
    besideOne(selected[0]!);
  }

  /** Delete or Backspace takes the selected cards off the canvas and unlinks the selected lines, with Undo. */
  function ondelete(ids: string[]) {
    if (ui.open) return;
    const cardIds = ids.filter((id) => r.tasks.has(id));
    const gone = ids.map((id) => r.links.get(id)).filter((l): l is Link => !!l && !l.deleted);
    if (!cardIds.length && !gone.length) return;
    const putBack = unplace(r, canvas, cardIds);
    for (const l of gone) r.edit('link', l.id, { deleted: true });
    const what = [
      cardIds.length === 1 ? screen.key(r.tasks.get(cardIds[0]!)!) : cardIds.length ? `${cardIds.length} cards` : '',
      gone.length === 1 ? 'a link' : gone.length ? `${gone.length} links` : '',
    ].filter(Boolean);
    ui.toast = {
      text: cardIds.length ? `Took ${what.join(' and ')} off the canvas` : `Removed ${what[0]}`,
      undo: () => {
        putBack();
        for (const l of gone) r.edit('link', l.id, { deleted: false });
      },
    };
  }

  /** A line drawn from one card to another links them; onto the ground, it starts a new card there. */
  function onconnect(link: CanvasLink) {
    if (!r.tasks.has(link.from)) return;
    if (link.to === undefined) return besideOne(link.from, link.at);
    if (!r.tasks.has(link.to)) return;
    const id = addLink(r, link.from, link.to, 'relates');
    if (id) selected = [id];
  }

  /** How each kind of link looks: a plain line relates, an arrow blocks, a dashed arrow led to. */
  function look(l: Link) {
    if (l.kind === 'blocks') return { end: 'arrow' as const, line: 'solid' as const, label: 'blocks' };
    if (l.kind === 'source') return { end: 'arrow' as const, line: 'dashed' as const, label: undefined };
    return { end: 'none' as const, line: 'solid' as const, label: undefined };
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
      {ondelete}
      {onconnect}
      {ondropat}
      {canDrop}
      fitOnMount={!seen}
    >
      {#each lines as l (l.id)}
        <CanvasConnector id={l.id} from={l.from_id!} to={l.to_id!} {...look(l)} />
      {/each}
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
