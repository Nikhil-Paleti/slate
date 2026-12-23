<script lang="ts">
  // A task's checklist, in its panel: tick, edit in place, add at the end,
  // drag the handle (or press ↑/↓ on it) to reorder. Pasting several lines
  // into the new-item box adds one item per line, for shopping lists.
  import { Button, Checkbox, DragHandle, Icon, ListGroup, ListRow, ProgressCount, TextField } from 'mica';
  import { addItem, moveItem, removeItem, renameItem, restoreItem, toggleItem } from '../lib/checklist';
  import type { Screen } from '../lib/screen.svelte';
  import type { CheckItem, Task } from '../lib/types';
  import { titleOf } from '../lib/names';
  import { oneLine } from '../lib/view';

  let { screen, task }: { screen: Screen; task: Task } = $props();
  const replica = $derived(screen.session.replica);
  const items = $derived(screen.checklistOf(task));
  const progress = $derived(screen.checklistProgressOf(task));

  let draft = $state('');
  let box: HTMLElement | undefined = $state();
  const rowId = (id: string) => `check-${id}`;
  let drag = $state<{ id: string; y: number; dy: number; index: number } | null>(null);

  function add(e: SubmitEvent) {
    e.preventDefault();
    if (addItem(replica, task.id, draft, items)) draft = '';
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
      if (addItem(replica, task.id, bare(line), list)) list = screen.checklistOf(task);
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
        <ProgressCount format="long" value={progress.done} max={progress.total} label="Checklist of {titleOf(task)}" />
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
          quiet
          multiline
          grow
          label="Item text"
          hideLabel
          value={k.text}
          onchange={(e: Event & { currentTarget: HTMLTextAreaElement }) => {
            renameItem(replica, k, oneLine(e.currentTarget.value));
            e.currentTarget.value = replica.checkitems.get(k.id)?.text ?? k.text;
          }}
          onkeydown={(e: KeyboardEvent & { currentTarget: HTMLTextAreaElement }) => {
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
            {#snippet icon()}<Icon name="close" />{/snippet}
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
</style>
