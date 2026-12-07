<script lang="ts">
  let { done, total, size = 14 }: { done: number; total: number; size?: number } = $props();
  const C = 2 * Math.PI * 5;
  const filled = $derived(total ? (done / total) * C : 0);
</script>

<svg width={size} height={size} viewBox="0 0 14 14" aria-hidden="true">
  <circle cx="7" cy="7" r="5" class="track" />
  <circle cx="7" cy="7" r="5" class="fill" stroke-dasharray="{filled} {C}" transform="rotate(-90 7 7)" />
</svg>

<style>
  svg {
    flex: none;
  }

  circle {
    fill: none;
    stroke-width: 2.2;
  }

  .track {
    stroke: var(--mica-gray-5);
  }

  .fill {
    stroke: var(--c, var(--mica-accent));
  }
</style>
