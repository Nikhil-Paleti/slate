<script lang="ts">
  // The running timer, wherever it shows: what's being timed, a clock that
  // ticks every second, and a stop button. Nothing shows when no timer runs.
  import type { Screen } from '../lib/screen.svelte';
  import { durationOf, formatClock, stopTimer } from '../lib/time';

  let { screen }: { screen: Screen } = $props();
  const running = $derived(screen.running);
  const issue = $derived(screen.runningIssue);

  let now = $state(Date.now());
  $effect(() => {
    if (!running) return;
    now = Date.now();
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });
</script>

{#if running && issue}
  <div class="timer" role="status" aria-label="Timer running on {screen.key(issue)}">
    <span class="live" aria-hidden="true"></span>
    <button type="button" class="what" onclick={() => (screen.ui.open = issue.id)}>
      <span class="key mono">{screen.key(issue)}</span>
      <span class="title">{issue.title || 'Untitled'}</span>
    </button>
    <span class="clock mono">{formatClock(durationOf(running, now))}</span>
    <button type="button" class="stop" aria-label="Stop timer" title="Stop timer" onclick={() => stopTimer(screen.session.replica, Date.now())}>
      <svg width="9" height="9" viewBox="0 0 10 10" fill="currentColor" aria-hidden="true"><rect x="1" y="1" width="8" height="8" rx="1.5" /></svg>
    </button>
  </div>
{/if}

<style>
  .timer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 6px 7px 10px;
    border-radius: var(--mica-radius-xl);
    background: var(--mica-gray-3);
    font-size: 12.5px;
  }

  .live {
    width: 7px;
    height: 7px;
    flex: none;
    border-radius: 50%;
    background: var(--mica-ok);
    animation: pulse 1.6s ease-in-out infinite;
  }

  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }

  .what {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 6px;
    text-align: left;
    color: var(--mica-text);
  }

  .key {
    flex: none;
    color: var(--mica-text-2);
  }

  .title {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .clock {
    flex: none;
    color: var(--mica-ok);
    font-variant-numeric: tabular-nums;
  }

  .stop {
    flex: none;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: 7px;
    color: var(--mica-text-2);
  }

  .stop:hover {
    color: var(--urgent);
    background: var(--mica-gray-5);
  }

  @media (max-width: 760px) {
    .timer {
      font-size: 15px;
      padding: 10px 8px 10px 14px;
    }

    .stop {
      width: 36px;
      height: 36px;
    }
  }
</style>
