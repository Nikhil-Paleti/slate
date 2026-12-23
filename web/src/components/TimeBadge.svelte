<script lang="ts">
  // A task's time on list rows and board cards. With an estimate: the
  // estimate on an hourglass until time is tracked, then time against it on
  // a mica EstimateBar, red past it. Without one: "◷ 1h 30m" once time is
  // tracked. `compact` (a list column) writes time against the estimate as
  // text only, "6h 30m / 3h", red past it.
  import { Badge, EstimateBar, Icon, formatDuration } from 'mica';
  import { formatLength, type TaskTime } from '../lib/time';

  let {
    time,
    estimate = null,
    label = 'Time',
    compact = false,
  }: {
    time: TaskTime | null;
    /** Timers are gone; it goes once the rows and cards stop passing it. */
    running?: boolean;
    /** The task's estimate in minutes, if it has one. */
    estimate?: number | null;
    /** What the bar is for, for screen readers: "Time on WRK-12". */
    label?: string;
    /** Text only, no bar: for a narrow list column. */
    compact?: boolean;
  } = $props();
  const ms = $derived(time?.total ?? 0);
  const over = $derived(estimate !== null && ms / 60_000 > estimate);
</script>

{#if compact && estimate !== null && ms > 0}
  <span
    class="time"
    aria-label="{label}: {formatDuration(Math.floor(ms / 60_000))} of {formatDuration(estimate)}"
  >
    <Badge size="sm" variant={over ? 'soft' : 'outline'} color={over ? 'danger' : undefined}>
      {#snippet icon()}<Icon name="clock" size="sm" />{/snippet}
      {formatDuration(Math.floor(ms / 60_000))} / {formatDuration(estimate)}
    </Badge>
  </span>
{:else if estimate !== null && ms > 0}
  <span class="time">
    <EstimateBar
      value={Math.floor(ms / 60_000)}
      limit={estimate}
      {label}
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
{:else if ms > 0}
  <span class="time" aria-label="{formatLength(ms)} tracked">
    <Badge size="sm" variant="outline">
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
