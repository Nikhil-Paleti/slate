<script lang="ts" generics="T">
  // A small menu for picking one value by keyboard: the S and P shortcuts.
  // Arrows or J/K move, Enter or the option's number picks, Escape closes.
  // A headerless mica Dialog holding a mica list, so it owns the keyboard
  // while open and gives focus back when it closes.
  import { Dialog, Kbd, ListGroup, ListRow } from 'mica';
  import { tick, untrack, type Snippet } from 'svelte';

  let {
    title,
    options,
    current,
    onpick,
    onclose,
    icon,
  }: {
    title: string;
    options: { value: T; label: string }[];
    /** The value it has now, marked and highlighted first; none for a list of other places. */
    current?: T;
    onpick: (value: T) => void;
    onclose: () => void;
    icon: Snippet<[T]>;
  } = $props();

  const uid = $props.id();
  const rowId = (i: number) => `${uid}-option-${i}`;

  let open = $state(true);
  let at = $state(untrack(() => Math.max(0, options.findIndex((o) => o.value === current))));

  // The keyboard lives on the highlighted row's button.
  $effect(() => {
    const i = at;
    if (!open) return;
    void tick().then(() => document.querySelector<HTMLElement>(`#${CSS.escape(rowId(i))} button`)?.focus());
  });

  function pick(i: number) {
    const o = options[i];
    if (o) onpick(o.value);
    open = false;
  }

  function onkeydown(e: KeyboardEvent) {
    const k = e.key;
    if (k === 'ArrowDown' || k === 'j') at = Math.min(options.length - 1, at + 1);
    else if (k === 'ArrowUp' || k === 'k') at = Math.max(0, at - 1);
    else if (k === 'Enter') pick(at);
    else if (/^[1-9]$/.test(k) && Number(k) <= options.length) pick(Number(k) - 1);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<Dialog bind:open {title} headerless glass size="sm" {onclose}>
  <ListGroup {title} collapsible={false}>
    {#each options as o, i (i)}
      <ListRow
        size="sm"
        id={rowId(i)}
        selected={i === at}
        current={o.value === current}
        onclick={() => pick(i)}
        {onkeydown}
      >
        {#snippet leading()}{@render icon(o.value)}{/snippet}
        {o.label}
        {#snippet end()}<span aria-hidden="true"><Kbd keys={String(i + 1)} /></span>{/snippet}
      </ListRow>
    {/each}
  </ListGroup>
</Dialog>
