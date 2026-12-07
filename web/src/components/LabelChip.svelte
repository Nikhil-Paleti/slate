<script lang="ts">
  import type { Label } from '../lib/types';

  let { label }: { label: Label } = $props();
</script>

<span class="chip" style:--c={label.color || null}>{label.name}</span>

<style>
  .chip {
    display: inline-flex;
    align-items: center;
    padding: 1px 8px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 500;
    white-space: nowrap;
    color: var(--c, var(--mica-text-2));
    background: color-mix(in srgb, currentColor 14%, transparent);
  }
</style>
