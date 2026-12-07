<script lang="ts">
  // "☑ 2/5" on list rows and board cards for an issue with a checklist.
  import type { Progress } from '../lib/view';

  let { progress }: { progress: Progress } = $props();
  const all = $derived(progress.done === progress.total);
</script>

<span class="count" class:all aria-label="Checklist {progress.done} of {progress.total} done">
  <svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true">
    <rect x="1" y="1" width="10" height="10" rx="2.5" />
    <path d="m3.6 6.1 1.7 1.7 3.2-3.5" />
  </svg>
  {progress.done}/{progress.total}
</span>

<style>
  .count {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
    font-size: 11.5px;
    color: var(--mica-text-2);
    font-variant-numeric: tabular-nums;
  }

  .all {
    color: var(--mica-accent);
  }
</style>
