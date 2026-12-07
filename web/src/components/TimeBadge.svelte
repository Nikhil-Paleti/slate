<script lang="ts">
  // "◷ 1h 30m" on list rows and board cards for an issue with tracked time,
  // green while its timer runs.
  import { formatLength, type IssueTime } from '../lib/time';

  let { time, running }: { time: IssueTime | null; running: boolean } = $props();
  const ms = $derived(time?.total ?? 0);
</script>

{#if ms > 0 || running}
  <span class="time" class:running aria-label="{formatLength(ms)} tracked{running ? ', timer running' : ''}">
    <svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true">
      <circle cx="6" cy="6" r="4.9" />
      <path d="M6 3.4V6l1.8 1.1" />
    </svg>
    {formatLength(ms)}
  </span>
{/if}

<style>
  .time {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex: none;
    font-size: 11.5px;
    color: var(--mica-text-2);
    font-variant-numeric: tabular-nums;
  }

  .running {
    color: var(--mica-ok);
  }
</style>
