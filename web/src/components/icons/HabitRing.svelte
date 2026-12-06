<script lang="ts">
  // A habit's day as a ring: it fills as the count reaches the target and
  // shows a check once done. A skipped day shows a dash.
  let {
    count,
    target,
    skipped = false,
    size = 28,
  }: { count: number; target: number; skipped?: boolean; size?: number } = $props();
  const R = 10;
  const C = 2 * Math.PI * R;
  const done = $derived(count >= target);
  const filled = $derived(Math.min(count / target, 1) * C);
</script>

<svg width={size} height={size} viewBox="0 0 28 28" aria-hidden="true" class:done>
  <circle cx="14" cy="14" r={R} class="track" />
  {#if count > 0}
    <circle cx="14" cy="14" r={R} class="fill" stroke-dasharray="{filled} {C}" transform="rotate(-90 14 14)" />
  {/if}
  {#if done}
    <path d="M9.5 14.2l3 3 6-6.4" class="mark" />
  {:else if skipped}
    <path d="M10 14h8" class="mark skip" />
  {:else if target > 1 && count > 0}
    <text x="14" y="14" dy="0.35em">{count}</text>
  {/if}
</svg>

<style>
  svg {
    flex: none;
  }

  circle {
    fill: none;
    stroke-width: 3;
  }

  .track {
    stroke: var(--fill2);
  }

  .fill {
    stroke: var(--c, var(--green));
    stroke-linecap: round;
    transition: stroke-dasharray var(--fast) var(--ease);
  }

  .done .fill {
    fill: var(--c, var(--green));
  }

  .mark {
    fill: none;
    stroke: var(--on-accent);
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .skip {
    stroke: var(--sub);
  }

  text {
    font: 600 9px var(--font);
    fill: var(--ink);
    text-anchor: middle;
  }
</style>
