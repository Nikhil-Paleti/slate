<script lang="ts">
  // "◷ 1h 30m" on list rows and board cards for an issue with tracked time,
  // green while its timer runs.
  import { Badge, Icon } from 'mica';
  import { formatLength, type IssueTime } from '../lib/time';

  let { time, running }: { time: IssueTime | null; running: boolean } = $props();
  const ms = $derived(time?.total ?? 0);
</script>

{#if ms > 0 || running}
  <span class="time" class:running aria-label="{formatLength(ms)} tracked{running ? ', timer running' : ''}">
    <Badge size="sm" variant={running ? 'soft' : 'outline'} color="green">
      {#snippet icon()}<Icon name="clock" size="sm" />{/snippet}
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
