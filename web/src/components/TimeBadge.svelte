<script lang="ts">
  // A task's time on list rows and board cards. With an estimate: the
  // estimate on an hourglass until time is tracked, then time against it on
  // a mica EstimateBar, red past it. Without one: "◷ 1h 30m" once time is
  // tracked. Green while its timer runs.
  import { Badge, EstimateBar, Icon, formatDuration } from 'mica';
  import { formatLength, type TaskTime } from '../lib/time';

  let {
    time,
    running,
    estimate = null,
    label = 'Time',
  }: {
    time: TaskTime | null;
    running: boolean;
    /** The task's estimate in minutes, if it has one. */
    estimate?: number | null;
    /** What the bar is for, for screen readers: "Time on WRK-12". */
    label?: string;
  } = $props();
  const ms = $derived(time?.total ?? 0);
</script>

{#if estimate !== null && (ms > 0 || running)}
  <span class="time" class:running>
    <EstimateBar
      value={Math.floor(ms / 60_000)}
      limit={estimate}
      label="{label}{running ? ', timer running' : ''}"
      color="green"
      format={(m) => formatDuration(m)}
    />
  </span>
{:else if estimate !== null}
  <span class="time" aria-label="Estimate {formatDuration(estimate)}">
    <Badge size="sm" variant="outline">
      {#snippet icon()}<Icon name="hourglass" size="sm" />{/snippet}
      {formatDuration(estimate)}
    </Badge>
  </span>
{:else if ms > 0 || running}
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
