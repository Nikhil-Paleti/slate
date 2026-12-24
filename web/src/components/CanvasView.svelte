<script lang="ts" module>
  /**
   * Where each canvas was looked at, for while the app is open: opening a
   * task's panel beside the canvas draws it again, and it should come back
   * as it was, not fitted anew to the narrower room.
   */
  const views = new Map<string, { x: number; y: number; scale: number }>();
</script>

<script lang="ts">
  // A topic's or a space's canvas: all of its tasks and notes as
  // cards on a plane, done ones too, each subtask under its parent. Work
  // with no place yet gets one as the canvas opens or as it's made. Drag a
  // card (or Shift and the arrows) to move it, with its subtasks; resize a
  // note by its handles; Delete removes a selected link or frame, or takes
  // off a card of another home's work. Double-click or Enter opens one.
  // Frames are titled areas: drag one by its header and its cards come along.
  // A lane is a frame tied to a status: a task moved into it takes that status.
  // Double-click a frame's header (or Enter on it) to name it, color it or
  // make it a lane. The tool bar picks what dragging the ground does (Select
  // or Pan, V or H), draws a new frame (around the picked cards, or in the
  // middle of the view) and zooms. The minimap shows the whole canvas small;
  // click or drag in it to move the view. While cards are picked, a bar at
  // the top names them, with the keys that act on them and a Frame button.
  import { Button, EmptyState } from 'mica';
  import {
    CanvasConnector,
    CanvasFrame,
    CanvasItem,
    CanvasMinimap,
    CanvasSelectionBar,
    CanvasSurface,
    CanvasToolbar,
    type CanvasLink,
    type CanvasMove,
    type CanvasPoint,
    type CanvasRect,
  } from 'mica/canvas';
  import { tick, untrack } from 'svelte';
  import {
    CARD,
    addFrame,
    arrange,
    shownBounds,
    canvasId,
    cardsOn,
    frameAround,
    frameAt,
    framesOn,
    linksOff,
    linksOn,
    parentLines,
    moveCards,
    moveFrames,
    homedIn,
    placeBeside,
    placeHomed,
    removeFrames,
    resizeCard,
    resizeFrame,
    sizedNote,
    unplace,
    type Home,
  } from '../lib/canvas';
  import { setStatus } from '../lib/actions';
  import { asksForPlan, changeStatus } from '../lib/planning.svelte';
  import { isTyping, plain } from '../lib/keys';
  import { archive } from '../lib/put-away';
  import { addLink, linksBetween, removeLinks } from '../lib/links';
  import type { Screen } from '../lib/screen.svelte';
  import { isNote, type Link, type Task, type TaskStatus } from '../lib/types';
  import { STATUS_NAMES, isClosed } from '../lib/view';
  import CanvasCard from './CanvasCard.svelte';
  import CanvasHeights from './CanvasHeights.svelte';
  import FrameDialog from './FrameDialog.svelte';
  import OffCanvasLinks from './OffCanvasLinks.svelte';
  import { quoted } from '../lib/names';

  let { screen, home, name }: { screen: Screen; home: Home; name: string } = $props();
  const r = $derived(screen.session.replica);
  const ui = $derived(screen.ui);
  const canvas = $derived(canvasId(home.id));
  const cards = $derived(cardsOn(r, canvas));
  const lines = $derived(linksOn(r, cards));
  /** What each card is linked to that isn't here, for the count on it. */
  const away = $derived(linksOff(r, cards));
  const family = $derived(parentLines(cards));
  const frames = $derived(framesOn(r, canvas));
  // Everything homed here sits on the canvas: place what has no place yet,
  // now and whenever more work comes (from here, another device or an agent).
  $effect(() => {
    void r.tasks.size;
    for (const t of r.tasks.values()) void homedIn(r, home, t), void t.parent_id, void t.deleted;
    untrack(() => placeHomed(r, home));
  });

  let surface = $state<ReturnType<typeof CanvasSurface> | null>(null);
  const seen = untrack(() => views.get(canvasId(home.id)));
  let x = $state(seen?.x ?? 0);
  let y = $state(seen?.y ?? 0);
  let scale = $state(seen?.scale ?? 1);
  $effect(() => {
    views.set(canvas, { x, y, scale });
  });
  let selected = $state<string[]>([]);
  /** The height each card is drawn at, once the surface is up. */
  let heightOf: (id: string) => number | undefined = () => undefined;
  // Arrange, asked from the page header: lays the cards out by the heights they're drawn at, with Undo.
  $effect(() => {
    if (ui.arrangeAsk !== canvas) return;
    untrack(() => {
      ui.arrangeAsk = null;
      void arrangeHere();
    });
  });

  /**
   * Arranges twice: a card never on screen has no height yet, so the first
   * pass fits the view to bring every card on screen to be drawn, and the
   * second lays them out again by the heights they're drawn at. Undo puts
   * back the cards and the view as they were.
   */
  async function arrangeHere() {
    const before = { x, y, scale };
    const first = arrange(r, canvas, heightOf);
    await fitAll();
    await new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(done, 50))));
    const second = arrange(r, canvas, heightOf);
    await fitAll();
    ui.say('Arranged the canvas', () => {
      second();
      first();
      ({ x, y, scale } = before);
    });
  }

  /** Fits everything in the view, clear of the minimap and tool bar at the bottom. */
  async function fitAll() {
    await tick();
    const b = shownBounds(r, canvas, heightOf);
    if (b) surface?.fit({ x: b.x, y: b.y, width: b.w, height: b.h });
  }

  // A frame taken away (Cancel on a new one, or another device) leaves the selection.
  $effect(() => {
    const kept = selected.filter((id) => !r.frames.get(id)?.deleted);
    if (kept.length !== selected.length) untrack(() => (selected = kept));
  });

  /** The frame whose name, color and lane are being edited. */
  let editingFrame = $state<string | null>(null);
  /** Whether that frame was just drawn, so Cancel takes it back. */
  let freshFrame = $state(false);
  /** The pressed tool: what dragging the ground does. */
  let tool = $state('select');
  let width = $state(0);
  let height = $state(0);
  const TOOLS = [
    { value: 'select', label: 'Select', icon: 'cursor', hint: 'V' },
    { value: 'pan', label: 'Pan', icon: 'pan', hint: 'H' },
    { value: 'frame', label: 'Frame', icon: 'frame' },
  ];

  /** A new frame around the picked cards, or in the middle of the view; then its name. */
  function newFrame() {
    const around = cards.filter((c) => selected.includes(c.task.id)).map((c) => c.rect);
    const center = { x: x + width / 2 / scale, y: y + height / 2 / scale };
    const id = addFrame(r, home, around.length ? frameAround(around) : frameAt(center));
    selected = [id];
    editingFrame = id;
    freshFrame = true;
  }

  /** Keys that act on one picked card; with more picked, none of them do. */
  const HINTS = [
    { key: 'Enter', label: 'opens' },
    { key: 'L', label: 'links' },
    { key: 'Tab', label: 'adds beside' },
  ];
  const hints = $derived(selected.length === 1 && r.tasks.has(selected[0]!) ? HINTS : []);
  /** The one picked card's links to work off this canvas: here too, for the keyboard. */
  const pickedAway = $derived(selected.length === 1 ? away.get(selected[0]!) : undefined);
  /** Whether any picked item is a card, which a new frame can go around. */
  const cardPicked = $derived(selected.some((id) => r.tasks.has(id)));

  /** Archives the picked cards, one or many: they leave the canvas and keep their places on it. */
  function archivePicked() {
    const tasks = selected.map((id) => r.tasks.get(id)).filter((t): t is Task => !!t);
    selected = [];
    ui.selected = null;
    archive(screen, tasks);
  }

  /** Frame draws one and goes back to the tool before it. */
  function ontool(next: string) {
    if (next !== 'frame') return;
    tool = 'select';
    newFrame();
  }

  // One card picked is the task the rest of the app acts on (S, P, T, the panel).
  $effect(() => {
    const picked = selected.filter((id) => r.tasks.has(id));
    const one = picked.length === 1 && selected.length === 1 ? picked[0]! : null;
    untrack(() => {
      if (one && ui.selected !== one) ui.selected = one;
    });
  });
  /** Picks a card and moves the view to it, clear of the bars. */
  function show(id: string) {
    const rect = cards.find((c) => c.task.id === id)?.rect;
    if (!rect) return;
    selected = [id];
    surface?.reveal({ x: rect.x, y: rect.y, width: rect.w, height: rect.h || CARD.h });
  }
  // And a task picked elsewhere, like one just made beside a card, is picked here too.
  $effect(() => {
    const picked = ui.selected;
    untrack(() => {
      if (picked && !selected.includes(picked)) show(picked);
    });
  });

  /** The name of the topic or space a task lives in, when that's not this canvas's. */
  const livesIn = (task: Task): string | null => (own(task) ? null : (screen.homeOf(task)?.name ?? null));

  function open(id: string) {
    ui.selected = id;
    ui.open = id;
  }

  function onmove(moves: CanvasMove[]) {
    moveCards(r, canvas, moves);
    moveFrames(r, moves);
  }

  function onresize(id: string, box: CanvasRect) {
    const rect = { x: box.x, y: box.y, w: box.width, h: box.height };
    if (r.frames.has(id)) resizeFrame(r, id, rect);
    else resizeCard(r, canvas, id, rect);
  }

  /**
   * Tab beside a card starts a new one next to it, linked to it; so does a
   * line drawn out of a card onto the ground, there.
   */
  function besideOne(id: string, at?: CanvasPoint) {
    ui.addTo = { beside: { home, id, at } };
    ui.adding = '';
  }

  /** Tab on a card adds one beside it; E archives the picked ones; V and H press a tool. F, the canvas's own, fits. */
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || !plain(e) || isTyping(e) || ui.open || editingFrame) return;
    if (!(e.target as Element | null)?.closest?.('.canvas')) return;
    const key = e.shiftKey ? '' : e.key;
    // H goes on to the app too, as the end of N H (a new habit).
    if (key === 'v') {
      e.preventDefault();
      tool = 'select';
    } else if (key === 'h') tool = 'pan';
    else if (key === 'e' && cardPicked) {
      e.preventDefault();
      archivePicked();
    }
    else if (e.key === 'Tab' && !e.shiftKey && selected.length === 1 && r.tasks.has(selected[0]!)) {
      e.preventDefault();
      besideOne(selected[0]!);
    }
  }

  /**
   * Escape lets go of the picked cards even when focus isn't on the canvas,
   * as after picking a task on the list and switching here. mica handles it
   * when focus is on the canvas.
   */
  function letGo(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented || !plain(e) || isTyping(e)) return;
    if (ui.open || editingFrame || !selected.length) return;
    selected = [];
    ui.selected = null;
    e.preventDefault();
  }

  /** Whether a card is this home's own work, which always shows here. */
  const own = (t: Task) => homedIn(r, home, t);

  /**
   * Delete or Backspace removes the selected links and frames (their cards
   * stay put), and takes off the selected cards of other homes' work, with
   * Undo. This home's own work stays.
   */
  function ondelete(ids: string[]) {
    if (ui.open) return;
    const cardIds = ids.filter((id) => {
      const t = r.tasks.get(id);
      return !!t && !own(t);
    });
    const gone = ids.map((id) => r.links.get(id)).filter((l): l is Link => !!l && !l.deleted);
    const frameIds = ids.filter((id) => r.frames.get(id)?.deleted === false);
    if (!cardIds.length && !gone.length && !frameIds.length) return;
    const putBack = unplace(r, canvas, cardIds);
    const framesBack = removeFrames(r, frameIds);
    const linksBack = removeLinks(r, gone.flatMap((l) => linksBetween(r, l.from_id!, l.to_id!)));
    const removed = [
      gone.length === 1 ? 'a link' : gone.length ? `${gone.length} links` : '',
      frameIds.length === 1 ? 'a frame' : frameIds.length ? `${frameIds.length} frames` : '',
    ].filter(Boolean);
    const card = cardIds.length === 1 ? quoted(r.tasks.get(cardIds[0]!)!) : `${cardIds.length} cards`;
    const text = [cardIds.length ? `Took ${card} off the canvas` : '', removed.length ? `Removed ${removed.join(' and ')}` : '']
      .filter(Boolean)
      .join('. ');
    ui.say(text, () => {
      putBack();
      framesBack();
      linksBack();
    });
  }

  /**
   * Tasks moved into a lane take its status, with Undo; notes stay notes. One
   * with no plan asks for it first; among several, those keep the status they had.
   */
  function intoLane(lane: TaskStatus, ids: string[]) {
    const into = ids.map((id) => r.tasks.get(id)).filter((t): t is Task => !!t && !isNote(t) && t.status !== lane);
    if (into.length === 1 && asksForPlan(into[0]!, lane)) return void changeStatus(screen, into[0]!, lane);
    const moved = into.filter((t) => !asksForPlan(t, lane)).map((t) => ({ task: t, was: t.status }));
    const left = into.length - moved.length;
    const plan = left ? `${left === 1 ? '1 task needs' : `${left} tasks need`} an estimate and a day first` : '';
    if (!moved.length) return plan ? ui.say(plan) : undefined;
    for (const m of moved) setStatus(r, m.task, lane);
    const what = moved.length === 1 ? quoted(moved[0]!.task) : `${moved.length} tasks`;
    ui.say(`${what} set to ${STATUS_NAMES[lane]}${plan && `. ${plan}`}`, () => {
      for (const m of moved) setStatus(r, r.tasks.get(m.task.id)!, m.was);
    });
  }

  /** A line drawn from one card to another makes them related, unless they're connected; onto the ground, it starts a new card there. */
  function onconnect(link: CanvasLink) {
    if (!r.tasks.has(link.from)) return;
    if (link.to === undefined) return besideOne(link.from, link.at);
    if (!r.tasks.has(link.to)) return;
    const ends = [link.from, link.to];
    const line = lines.find((l) => ends.includes(l.from_id!) && ends.includes(l.to_id!));
    const id = line?.id ?? addLink(r, link.from, link.to, 'relates');
    if (id) selected = [id];
  }

  /** Said after a card's name and kind: how many of its links go off this canvas. */
  const offWords = (id: string) => {
    const n = away.get(id)?.length;
    return n ? { 'aria-description': `${n} ${n === 1 ? 'link' : 'links'} off this canvas` } : {};
  };

  /** Puts work a card is linked to here, beside the card, with Undo; the line between them shows. */
  function putHere(besideId: string, task: Task) {
    placeBeside(r, home, besideId, task.id);
    show(task.id);
    ui.say(`Put ${quoted(task)} on this canvas`, () => void unplace(r, canvas, [task.id]));
  }

  /**
   * How two cards are connected: blocks is an arrow with its name on it, and
   * related a plain, quieter line.
   */
  function look(l: Link) {
    if (l.kind === 'blocks') return { end: 'arrow' as const, line: 'solid' as const, label: 'blocks', class: 'blocks' };
    return { end: 'none' as const, line: 'solid' as const, class: 'relates', color: 'gray' };
  }

</script>

<svelte:window onkeydown={letGo} />

<div class="canvas" role="presentation" {onkeydown}>
  <div class="plane" bind:clientWidth={width} bind:clientHeight={height}>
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
      ground={tool === 'pan' ? 'pan' : 'select'}
      fitOnMount={!seen}
    >
      <CanvasHeights onready={(h) => (heightOf = h)} />
      {#each frames as f (f.frame.id)}
        <CanvasFrame
          id={f.frame.id}
          label={f.frame.name || 'Untitled frame'}
          x={f.rect.x}
          y={f.rect.y}
          width={f.rect.w}
          height={f.rect.h}
          color={f.frame.color || undefined}
          lane={!!f.frame.lane}
          hint={f.frame.lane ? `Sets ${STATUS_NAMES[f.frame.lane]}` : undefined}
          onadd={f.frame.lane ? (ids) => intoLane(f.frame.lane!, ids) : undefined}
          onopen={(id) => ((editingFrame = id), (freshFrame = false))}
        />
      {/each}
      <!-- A subtask hangs under its parent by a heavier fixed line: drawn
           from the subtask's parent, never selected or deleted like a link. -->
      {#each family as f (f.child)}
        <CanvasConnector from={f.parent} to={f.child} fromSide="bottom" toSide="top" end="none" weight="heavy" interactive={false} class="parent-line" />
      {/each}
      {#each lines as l (l.id)}
        <CanvasConnector id={l.id} from={l.from_id!} to={l.to_id!} {...look(l)} />
      {/each}
      {#each cards as card (card.task.id)}
        <CanvasItem
          id={card.task.id}
          label={card.task.title || 'Untitled'}
          {...offWords(card.task.id)}
          x={card.rect.x}
          y={card.rect.y}
          width={card.rect.w}
          height={isNote(card.task) && sizedNote(card.rect) ? card.rect.h : undefined}
          resizable={isNote(card.task)}
          tint={isNote(card.task) ? 'amber' : undefined}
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
              faded={screen.fadedCards ? screen.fadedCards.has(card.task.id) : !isNote(card.task) && isClosed(card.task)}
              livesIn={livesIn(card.task)}
              away={away.get(card.task.id)}
              onopen={open}
              onput={(other) => putHere(card.task.id, other)}
              sized={isNote(card.task) && sizedNote(card.rect)}
            />
          {/snippet}
        </CanvasItem>
      {/each}
      {#snippet overlay()}
        <CanvasMinimap />
        <CanvasSelectionBar {hints}>
          {#snippet children()}
            {#if pickedAway}
              <OffCanvasLinks {screen} links={pickedAway} onopen={open} onput={(other) => putHere(selected[0]!, other)} />
            {/if}
            {#if cardPicked}
              <Button size="sm" variant="ghost" onclick={newFrame}>Frame</Button>
              <Button size="sm" variant="ghost" title="Archive (E)" onclick={archivePicked}>Archive</Button>
            {/if}
          {/snippet}
        </CanvasSelectionBar>
        <CanvasToolbar tools={TOOLS} bind:tool {ontool} />
      {/snippet}
    </CanvasSurface>
    {#if editingFrame}
      <FrameDialog
        replica={r}
        frameId={editingFrame}
        fresh={freshFrame}
        onclose={() => (editingFrame = null)}
      />
    {/if}
    {#if !cards.length}
      <div class="empty">
        <EmptyState title="Nothing here yet" description={`Tasks and notes you add to ${name} show up on its canvas.`} />
      </div>
    {/if}
  </div>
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



  .empty {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    pointer-events: none;
  }



</style>
