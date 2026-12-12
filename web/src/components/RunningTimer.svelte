<script lang="ts">
  // The running timers, wherever they show: one mica TimerBar for each,
  // the one started last on top, each with what's being timed, a clock that
  // ticks every second and its own stop button. Nothing shows when no timer
  // runs.
  import { TimerBar, media } from 'mica';
  import type { Screen } from '../lib/screen.svelte';
  import { stopTask } from '../lib/time';
  import type { Task } from '../lib/types';

  let { screen }: { screen: Screen } = $props();
  const timers = $derived(
    screen.timers.flatMap((e) => {
      const task = e.task_id ? screen.session.replica.tasks.get(e.task_id) : undefined;
      return e.started_at && task && !task.deleted ? [{ id: e.id, since: e.started_at, task: task as Task }] : [];
    }),
  );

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

{#if timers.length}
  <div class="timers">
    {#each timers as t (t.id)}
      <TimerBar
        since={t.since}
        title={t.task.title || 'Untitled'}
        tag={screen.key(t.task)}
        size={wide ? 'sm' : 'md'}
        onopen={() => (screen.ui.open = t.task.id)}
        onstop={() => stopTask(screen.session.replica, t.task.id, Date.now())}
      />
    {/each}
  </div>
{/if}

<style>
  .timers {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-1);
  }
</style>
