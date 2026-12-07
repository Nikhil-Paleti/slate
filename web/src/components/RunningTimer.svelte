<script lang="ts">
  // The running timer, wherever it shows: what's being timed, a clock that
  // ticks every second, and a stop button. Nothing shows when no timer runs.
  import { TimerBar, media } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import { stopTimer } from '../lib/time';

  let { screen }: { screen: Screen } = $props();
  const running = $derived(screen.running);
  const issue = $derived(screen.runningIssue);

  /** Phones get the bigger, touch-sized bar. */
  let wide = $state(true);
  $effect(() => {
    if (typeof matchMedia !== 'function') return;
    const query = matchMedia(media('sm'));
    const update = () => (wide = query.matches);
    update();
    query.addEventListener('change', update);
    return () => query.removeEventListener('change', update);
  });
</script>

{#if running?.started_at && issue}
  <TimerBar
    since={running.started_at}
    title={issue.title || 'Untitled'}
    tag={screen.key(issue)}
    size={wide ? 'sm' : 'md'}
    onopen={() => (screen.ui.open = issue.id)}
    onstop={() => stopTimer(screen.session.replica, Date.now())}
  />
{/if}
