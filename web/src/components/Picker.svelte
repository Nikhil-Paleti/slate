<script lang="ts" generics="T">
  // A small menu for picking one value by keyboard: the S and P shortcuts.
  // Arrows or J/K move, Enter or the option's number picks, Escape closes.
  import { untrack, type Snippet } from 'svelte';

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
    current: T;
    onpick: (value: T) => void;
    onclose: () => void;
    icon: Snippet<[T]>;
  } = $props();

  let at = $state(untrack(() => Math.max(0, options.findIndex((o) => o.value === current))));
  let menu: HTMLElement | undefined = $state();
  $effect(() => menu?.focus());

  function pick(i: number) {
    const o = options[i];
    if (o) onpick(o.value);
    onclose();
  }

  function onkeydown(e: KeyboardEvent) {
    const k = e.key;
    if (k === 'ArrowDown' || k === 'j') at = Math.min(options.length - 1, at + 1);
    else if (k === 'ArrowUp' || k === 'k') at = Math.max(0, at - 1);
    else if (k === 'Enter') pick(at);
    else if (k === 'Escape') onclose();
    else if (/^[1-9]$/.test(k) && Number(k) <= options.length) pick(Number(k) - 1);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div class="back" role="presentation" onclick={onclose}></div>
<div class="menu glass" role="listbox" aria-label={title} tabindex="-1" bind:this={menu} {onkeydown}>
  <div class="title">{title}</div>
  {#each options as o, i (i)}
    <button
      type="button"
      role="option"
      aria-selected={o.value === current}
      class:at={i === at}
      onmouseenter={() => (at = i)}
      onclick={() => pick(i)}
    >
      {@render icon(o.value)}
      <span class="label">{o.label}</span>
      {#if o.value === current}<span class="check" aria-hidden="true">✓</span>{/if}
      <span class="kbd" aria-hidden="true">{i + 1}</span>
    </button>
  {/each}
</div>

<style>
  .back {
    position: fixed;
    inset: 0;
    z-index: 20;
  }

  .menu {
    position: fixed;
    top: 22%;
    left: 50%;
    transform: translateX(-50%);
    width: 260px;
    padding: 6px;
    border-radius: var(--mica-radius-xl);
    z-index: 21;
    outline: none;
  }

  .title {
    font-size: var(--mica-font-size-xs);
    font-weight: 600;
    color: var(--mica-text-2);
    padding: 6px 8px;
  }

  button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 7px 8px;
    border-radius: 7px;
    font-size: 13px;
    text-align: left;
  }

  button.at {
    background: var(--mica-accent-soft);
  }

  .label {
    flex: 1;
  }

  .check {
    color: var(--mica-accent);
  }
</style>
