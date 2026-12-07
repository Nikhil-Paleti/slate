<script lang="ts">
  // An issue's checklist, in its panel: tick, edit in place, add at the end,
  // drag the handle (or press ↑/↓ on it) to reorder. Pasting several lines
  // into the new-item box adds one item per line, for shopping lists.
  import { Button, Checkbox, DragHandle, ListGroup, ListRow, ProgressCount, TextField } from 'mica';
  import { addItem, moveItem, removeItem, renameItem, restoreItem, toggleItem } from '../lib/checklist';
  import type { Screen } from '../lib/screen.svelte';
  import type { CheckItem, Issue } from '../lib/types';

  let { screen, issue }: { screen: Screen; issue: Issue } = $props();
  const replica = $derived(screen.session.replica);
  const items = $derived(screen.checklistOf(issue));
  const progress = $derived(screen.checklistProgressOf(issue));

  let draft = $state('');
  let box: HTMLElement | undefined = $state();
  const rowId = (id: string) => `check-${id}`;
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
    const rows = [...(box?.querySelectorAll<HTMLElement>('li.check-item') ?? [])].filter((r) => r.id !== rowId(id));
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

<div class="checklist" bind:this={box}>
  <ListGroup title="Checklist" collapsible={false}>
    {#snippet actions()}
      {#if progress}
        <ProgressCount format="long" done={progress.done} total={progress.total} label="Checklist of {screen.key(issue)}" />
      {/if}
    {/snippet}
    {#each items as k (k.id)}
      <ListRow
        size="sm"
        id={rowId(k.id)}
        class="check-item"
        muted={k.done}
        selected={drag?.id === k.id}
        style={drag?.id === k.id ? `transform: translateY(${drag.dy}px); z-index: 1` : undefined}
      >
        {#snippet leading()}
          <Checkbox shape="round" aria-label={k.text} checked={k.done} onchange={() => toggleItem(replica, k)} />
        {/snippet}
        <TextField
          size="sm"
          label="Item text"
          hideLabel
          value={k.text}
          onchange={(e: Event & { currentTarget: HTMLInputElement }) => {
            renameItem(replica, k, e.currentTarget.value);
            e.currentTarget.value = replica.checkitems.get(k.id)?.text ?? k.text;
          }}
          onkeydown={(e: KeyboardEvent & { currentTarget: HTMLInputElement }) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              e.currentTarget.blur();
            }
          }}
        />
        {#snippet end()}
          <DragHandle
            label="Move {k.text} (↑ or ↓)"
            onpointerdown={(e) => grab(e, k)}
            onpointermove={follow}
            onpointerup={drop}
            onpointercancel={() => (drag = null)}
            onkeydown={(e) => nudge(e, k)}
          />
          <Button variant="ghost" size="sm" label="Remove {k.text}" onclick={() => remove(k)}>
            {#snippet icon()}
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
                <path d="M6 6l12 12M18 6 6 18" />
              </svg>
            {/snippet}
          </Button>
        {/snippet}
      </ListRow>
    {/each}
  </ListGroup>
  <form onsubmit={add}>
    <TextField size="sm" label="New checklist item" hideLabel placeholder="Add an item" bind:value={draft} onpaste={paste} />
  </form>
</div>

<style>
  .checklist {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  /* 16px keeps iOS from zooming in when a field gets focus. */
  @media (max-width: 760px) {
    .checklist :global(input[type='text']) {
      font-size: 16px;
    }
  }
</style>
