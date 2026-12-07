<script lang="ts">
  // An issue's checklist, in its panel: tick, edit in place, add at the end,
  // drag the handle (or press ↑/↓ on it) to reorder. Pasting several lines
  // into the new-item box adds one item per line, for shopping lists.
  import { addItem, moveItem, removeItem, renameItem, restoreItem, toggleItem } from '../lib/checklist';
  import type { Screen } from '../lib/screen.svelte';
  import type { CheckItem, Issue } from '../lib/types';

  let { screen, issue }: { screen: Screen; issue: Issue } = $props();
  const replica = $derived(screen.session.replica);
  const items = $derived(screen.checklistOf(issue));
  const progress = $derived(screen.checklistProgressOf(issue));

  let draft = $state('');
  let box: HTMLElement | undefined = $state();
  let drag = $state<{ id: string; y: number; dy: number; index: number } | null>(null);

  function add(e: SubmitEvent) {
    e.preventDefault();
    if (addItem(replica, issue.id, draft, items)) draft = '';
  }

  /** "- [ ] eggs", "* milk", "• bread", "1. jam": just the words. */
  function bare(line: string): string {
    return line.replace(/^\s*(?:[-*•]\s*(?:\[[ xX]\]\s*)?|\d+[.)]\s+)/, '').trim();
  }

  function paste(e: ClipboardEvent) {
    const text = e.clipboardData?.getData('text') ?? '';
    if (!text.includes('\n')) return;
    e.preventDefault();
    let list = items;
    for (const line of text.split(/\r?\n/)) {
      if (addItem(replica, issue.id, bare(line), list)) list = screen.checklistOf(issue);
    }
    draft = '';
  }

  function remove(k: CheckItem) {
    removeItem(replica, k);
    screen.ui.say(`Removed “${k.text}”`, () => restoreItem(replica, k));
  }

  /** Where the pointer would drop the item, counting the other items. */
  function dropIndex(id: string, y: number): number {
    const rows = [...(box?.querySelectorAll<HTMLElement>('[data-item]') ?? [])].filter((r) => r.dataset.item !== id);
    let i = 0;
    for (const r of rows) {
      const b = r.getBoundingClientRect();
      if (y > b.top + b.height / 2) i++;
    }
    return i;
  }

  function grab(e: PointerEvent, k: CheckItem) {
    if (e.button !== 0) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    drag = { id: k.id, y: e.clientY, dy: 0, index: items.indexOf(k) };
  }

  function follow(e: PointerEvent) {
    if (!drag) return;
    drag.dy = e.clientY - drag.y;
    drag.index = dropIndex(drag.id, e.clientY);
  }

  function drop() {
    const d = drag;
    drag = null;
    if (!d) return;
    if (d.index !== items.findIndex((k) => k.id === d.id)) moveItem(replica, items, d.id, d.index);
  }

  function nudge(e: KeyboardEvent, k: CheckItem) {
    const at = items.indexOf(k);
    const to = e.key === 'ArrowUp' ? at - 1 : e.key === 'ArrowDown' ? at + 1 : -1;
    if (to < 0 || to >= items.length) return;
    e.preventDefault();
    moveItem(replica, items, k.id, to);
    const handle = e.currentTarget as HTMLElement;
    queueMicrotask(() => handle.focus());
  }
</script>

<div class="checklist">
  <div class="subhead">
    Checklist
    {#if progress}
      <span class="bar" role="img" aria-label="{progress.done} of {progress.total} done">
        <span style:width="{(progress.done / progress.total) * 100}%"></span>
      </span>
      <span class="of">{progress.done} of {progress.total}</span>
    {/if}
  </div>
  <div class="box" bind:this={box}>
    {#each items as k (k.id)}
      <div
        class="item"
        class:done={k.done}
        class:lifted={drag?.id === k.id}
        data-item={k.id}
        style:transform={drag?.id === k.id ? `translateY(${drag.dy}px)` : null}
      >
        <button
          type="button"
          class="check"
          role="checkbox"
          aria-checked={k.done}
          aria-label={k.text}
          onclick={() => toggleItem(replica, k)}
        >
          {#if k.done}
            <svg width="10" height="10" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2.2" aria-hidden="true">
              <path d="m2.5 6.3 2.4 2.4 4.6-5" />
            </svg>
          {/if}
        </button>
        <input
          class="text"
          aria-label="Item text"
          value={k.text}
          onchange={(e) => {
            renameItem(replica, k, e.currentTarget.value);
            e.currentTarget.value = replica.checkitems.get(k.id)?.text ?? k.text;
          }}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              e.currentTarget.blur();
            }
          }}
        />
        <button
          type="button"
          class="handle"
          aria-label="Move {k.text} (↑ or ↓)"
          onpointerdown={(e) => grab(e, k)}
          onpointermove={follow}
          onpointerup={drop}
          onpointercancel={() => (drag = null)}
          onkeydown={(e) => nudge(e, k)}
        >
          <svg width="10" height="14" viewBox="0 0 10 14" fill="currentColor" aria-hidden="true">
            <circle cx="3" cy="3" r="1.2" /><circle cx="7" cy="3" r="1.2" />
            <circle cx="3" cy="7" r="1.2" /><circle cx="7" cy="7" r="1.2" />
            <circle cx="3" cy="11" r="1.2" /><circle cx="7" cy="11" r="1.2" />
          </svg>
        </button>
        <button type="button" class="del" aria-label="Remove {k.text}" onclick={() => remove(k)}>×</button>
      </div>
    {/each}
    <form class="item new" onsubmit={add}>
      <span class="plus" aria-hidden="true">+</span>
      <input aria-label="New checklist item" placeholder="Add an item" bind:value={draft} onpaste={paste} />
    </form>
  </div>
</div>

<style>
  .subhead {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    font-size: 13px;
    margin-bottom: 6px;
  }

  .bar {
    margin-left: auto;
    display: block;
    width: 80px;
    height: 6px;
    border-radius: 3px;
    background: var(--mica-gray-5);
    overflow: hidden;
  }

  .bar span {
    display: block;
    height: 100%;
    background: var(--mica-accent);
  }

  .of {
    font-size: 12px;
    font-weight: 400;
    color: var(--mica-text-2);
  }

  .box {
    border-radius: var(--mica-radius-xl);
    overflow: hidden;
    background: var(--mica-gray-3);
  }

  .item {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 8px 0 12px;
    border-bottom: 1px solid var(--mica-line);
    font-size: 13px;
  }

  .item.new {
    border-bottom: 0;
  }

  .item.lifted {
    z-index: 1;
    background: var(--mica-raised);
    box-shadow: var(--mica-shadow);
  }

  .check {
    width: 16px;
    height: 16px;
    flex: none;
    border-radius: 5px;
    border: 1.5px solid var(--mica-text-2);
    display: grid;
    place-items: center;
    color: var(--mica-on-accent);
  }

  .done .check {
    background: var(--mica-accent);
    border-color: var(--mica-accent);
  }

  .text,
  .new input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    font-size: 13px;
    color: var(--mica-text);
    outline: none;
    text-overflow: ellipsis;
  }

  .done .text {
    color: var(--mica-text-2);
    text-decoration: line-through;
  }

  .handle,
  .del {
    flex: none;
    width: 22px;
    height: 26px;
    display: grid;
    place-items: center;
    color: var(--mica-text-2);
    opacity: 0;
  }

  .handle {
    cursor: grab;
    touch-action: none;
  }

  .del {
    font-size: 16px;
  }

  .del:hover {
    color: var(--urgent);
  }

  .item:hover .handle,
  .item:hover .del,
  .item:focus-within .handle,
  .item:focus-within .del,
  .lifted .handle {
    opacity: 1;
  }

  .plus {
    width: 16px;
    text-align: center;
    color: var(--mica-text-2);
  }

  /* Fingers, not a mouse: no hover to reveal the handle and ×, so show
     them; rows and targets big enough to tap. */
  @media (hover: none) {
    .handle,
    .del {
      opacity: 1;
    }
  }

  @media (max-width: 760px) {
    .item {
      height: 44px;
      gap: 12px;
      padding: 0 4px 0 14px;
    }

    .check {
      width: 22px;
      height: 22px;
      border-radius: 7px;
    }

    .check svg {
      width: 13px;
      height: 13px;
    }

    /* 16px keeps iOS from zooming in when the field gets focus. */
    .text,
    .new input {
      font-size: 16px;
    }

    .handle,
    .del {
      width: 36px;
      height: 40px;
    }

    .del {
      font-size: 20px;
    }

    .plus {
      width: 22px;
    }
  }
</style>
