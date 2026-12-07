<script lang="ts">
  // The board: a column per priority (or status), open issues as cards.
  // Drag a card with the mouse to change its priority or status and its
  // place; Shift with the arrow keys does the same from the keyboard.
  import { Button } from 'mica';
  import { moveCard } from '../lib/actions';
  import type { Screen } from '../lib/screen.svelte';
  import type { Column } from '../lib/view';
  import BoardCard from './BoardCard.svelte';
  import PriorityIcon from './icons/PriorityIcon.svelte';
  import StatusIcon from './icons/StatusIcon.svelte';

  let { screen }: { screen: Screen } = $props();
  const ui = $derived(screen.ui);

  interface Drag {
    id: string;
    x: number;
    y: number;
    dx: number;
    dy: number;
    active: boolean;
    over: string | null;
    index: number;
  }

  let drag = $state<Drag | null>(null);
  const columnEls: Record<string, HTMLElement> = {};

  function down(e: PointerEvent, id: string) {
    // Touch scrolls the board; cards there open with a tap and move from the panel.
    if (e.button !== 0 || e.pointerType === 'touch') return;
    drag = { id, x: e.clientX, y: e.clientY, dx: 0, dy: 0, active: false, over: null, index: 0 };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up, { once: true });
    window.addEventListener('keydown', cancelKey);
  }

  function move(e: PointerEvent) {
    if (!drag) return;
    drag.dx = e.clientX - drag.x;
    drag.dy = e.clientY - drag.y;
    if (!drag.active && Math.hypot(drag.dx, drag.dy) > 5) drag.active = true;
    if (!drag.active) return;
    const target = findTarget(e.clientX, e.clientY);
    drag.over = target?.key ?? null;
    drag.index = target?.index ?? 0;
  }

  /** The column under the pointer and where in it, counting the other cards. */
  function findTarget(x: number, y: number): { key: string; index: number } | null {
    for (const [key, el] of Object.entries(columnEls)) {
      const r = el.getBoundingClientRect();
      if (x < r.left || x > r.right) continue;
      const cards = [...el.querySelectorAll<HTMLElement>('[data-card]')].filter((c) => c.dataset.card !== drag?.id);
      const index = cards.findIndex((c) => {
        const b = c.getBoundingClientRect();
        return y < b.top + b.height / 2;
      });
      return { key, index: index === -1 ? cards.length : index };
    }
    return null;
  }

  function up() {
    stop();
    const d = drag;
    drag = null;
    if (!d) return;
    if (!d.active) {
      ui.selected = d.id;
      ui.open = d.id;
      return;
    }
    const col = screen.columns.find((c) => c.key === d.over);
    const issue = screen.session.replica.issues.get(d.id);
    if (col && issue) {
      moveCard(screen.session.replica, col, issue, d.index);
      ui.selected = d.id;
    }
  }

  function cancelKey(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    e.stopPropagation();
    stop();
    drag = null;
  }

  function stop() {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('keydown', cancelKey);
  }

  /** Opens quick-add with this column's status or priority (and the project being looked at). */
  function addIn(col: Column) {
    ui.addTo = col.status ? { status: col.status } : col.priority !== undefined ? { priority: col.priority } : null;
    ui.adding = '';
  }

  /** Where the drop placeholder goes in a column's list, counting the dragged card if it's there. */
  function placeholderAt(col: Column): number {
    if (!drag?.active || drag.over !== col.key) return -1;
    let seen = 0;
    for (let k = 0; k < col.issues.length; k++) {
      if (col.issues[k]!.id === drag.id) continue;
      if (seen === drag.index) return k;
      seen++;
    }
    return col.issues.length;
  }
</script>

{#snippet plus()}
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
    <path d="M12 5v14M5 12h14" />
  </svg>
{/snippet}

<div class="board" class:dragging={drag?.active}>
  {#each screen.columns as col (col.key)}
    {@const hole = placeholderAt(col)}
    <section class="col" class:over={drag?.active && drag.over === col.key} bind:this={columnEls[col.key]}>
      <h2>
        {#if col.status}<StatusIcon status={col.status} />{/if}
        {#if col.priority !== undefined}<PriorityIcon priority={col.priority} />{/if}
        {col.name}<span class="count">{col.issues.length}</span>
        <Button class="plus" variant="ghost" size="sm" label="New issue in {col.name}" onclick={() => addIn(col)}>
          {#snippet icon()}{@render plus()}{/snippet}
        </Button>
      </h2>
      {#if !col.issues.length && hole === -1}
        <div class="none">
          <Button variant="ghost" size="sm" onclick={() => addIn(col)}>
            {#snippet icon()}{@render plus()}{/snippet}
            New issue
          </Button>
        </div>
      {/if}
      {#each col.issues as issue, k (issue.id)}
        {#if k === hole}<div class="hole">Drop to set {col.name}</div>{/if}
        <BoardCard
          {screen}
          {issue}
          selected={ui.selected === issue.id}
          dragging={drag?.active && drag.id === issue.id ? drag : null}
          ondown={(e) => down(e, issue.id)}
          onopen={() => {
            ui.selected = issue.id;
            ui.open = issue.id;
          }}
        />
      {/each}
      {#if hole === col.issues.length}<div class="hole">Drop to set {col.name}</div>{/if}
    </section>
  {/each}
</div>

<style>
  .board {
    flex: 1;
    display: flex;
    gap: 10px;
    padding: 14px;
    align-items: flex-start;
    overflow: auto;
    overscroll-behavior: contain;
  }

  .board.dragging {
    cursor: grabbing;
    user-select: none;
  }

  .col {
    flex: 0 0 224px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border-radius: var(--mica-radius-2xl);
    background: var(--mica-gray-3);
    min-height: 120px;
  }

  .col.over {
    box-shadow: inset 0 0 0 2px var(--mica-accent);
  }

  h2 {
    margin: 2px 4px 4px;
    font-size: 13px;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .count {
    color: var(--mica-text-2);
    font-weight: 400;
  }

  h2 :global(.plus) {
    margin-left: auto;
  }

  .none {
    display: flex;
    justify-content: center;
    padding: 12px 0 8px;
  }

  .hole {
    height: 64px;
    border-radius: 11px;
    border: 1.5px dashed var(--mica-accent);
    display: grid;
    place-items: center;
    font-size: 12px;
    color: var(--mica-accent);
  }
</style>
