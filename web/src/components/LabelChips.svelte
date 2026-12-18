<script lang="ts">
  // A task's labels in a row that may be too narrow for them all: the chips
  // that fit show whole, and a "+N" stands for the rest, so none is cut
  // through the middle. The chips wrap onto a second line that is hidden;
  // whichever chip lands there is counted.
  import { Badge } from 'mica';
  import type { Label } from '../lib/types';

  let { labels }: { labels: Label[] } = $props();

  let line: HTMLElement | undefined = $state();
  let hidden = $state(0);

  function count() {
    if (!line) return;
    const chips = [...line.children] as HTMLElement[];
    const top = chips[0]?.offsetTop ?? 0;
    hidden = chips.filter((c) => c.offsetTop > top).length;
  }

  $effect(() => {
    void labels.length;
    count();
    if (!line || typeof ResizeObserver === 'undefined') return;
    const watch = new ResizeObserver(count);
    watch.observe(line);
    return () => watch.disconnect();
  });
</script>

<span class="label-chips" title={labels.map((l) => l.name).join(', ')}>
  <span class="line" bind:this={line}>
    {#each labels as label (label.id)}<Badge color={label.color || 'gray'} size="sm">{label.name}</Badge>{/each}
  </span>
  {#if hidden}<Badge variant="outline" size="sm">+{hidden}</Badge>{/if}
</span>

<style>
  .label-chips {
    display: flex;
    align-items: center;
    gap: var(--mica-space-1);
    min-width: 0;
    max-width: 100%;
  }

  /* One line of whole chips; any that don't fit drop to a second line, out of sight. */
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-1);
    min-width: 0;
    height: var(--mica-chip-sm);
    overflow: hidden;
  }
</style>
