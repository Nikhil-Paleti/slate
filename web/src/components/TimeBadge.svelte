<script lang="ts">
  // "◷ 1h 30m" on list rows and board cards for an issue with tracked time,
  // green while its timer runs.
  import { Badge } from 'mica';
  import { formatLength, type IssueTime } from '../lib/time';

  let { time, running }: { time: IssueTime | null; running: boolean } = $props();
  const ms = $derived(time?.total ?? 0);
</script>

{#if ms > 0 || running}
  <span class="time" class:running aria-label="{formatLength(ms)} tracked{running ? ', timer running' : ''}">
    <Badge size="sm" variant={running ? 'soft' : 'outline'} color="green">
      {#snippet icon()}
        <svg viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.4">
          <circle cx="6" cy="6" r="4.9" />
          <path d="M6 3.4V6l1.8 1.1" />
        </svg>
      {/snippet}
      {formatLength(ms)}
    </Badge>
  </span>
{/if}

<style>
  .time {
    display: inline-flex;
    flex: none;
    font-variant-numeric: tabular-nums;
  }
</style>
