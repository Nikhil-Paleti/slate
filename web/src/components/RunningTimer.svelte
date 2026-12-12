<script lang="ts">
  // The running timer, wherever it shows: what's being timed, a clock that
  // ticks every second, and a stop button. Nothing shows when no timer runs.
  import { TimerBar, media } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import { stopTask } from '../lib/time';

  let { screen }: { screen: Screen } = $props();
  const running = $derived(screen.running);
  const task = $derived(screen.runningTask);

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

{#if running?.started_at && task}
  <TimerBar
    since={running.started_at}
    title={task.title || 'Untitled'}
    tag={screen.key(task)}
    size={wide ? 'sm' : 'md'}
    onopen={() => (screen.ui.open = task.id)}
    onstop={() => stopTask(screen.session.replica, task.id, Date.now())}
  />
{/if}
