<script lang="ts">
  // The running timers, wherever they show: one mica TimerBar for each,
  // the one started last on top, each with what's being timed, a clock that
  // ticks every second and its own stop button. Nothing shows when no timer
  // runs.
  import { Button, TimerBar, media } from 'mica';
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
  /** The phone's other timers, opened. */
  let more = $state(false);
  $effect(() => {
    if (typeof matchMedia !== 'function') return;
    const query = matchMedia(media('sm'));
    const update = () => (wide = query.matches);
    update();
    query.addEventListener('change', update);
    return () => query.removeEventListener('change', update);
  });
</script>

<!-- On a phone, more than one bar would eat the page: the newest shows, and
     a +N beside it opens the rest. -->
{#if timers.length}
  <div class="timers">
    {#each wide || more ? timers : timers.slice(0, 1) as t, i (t.id)}
      <div class="row">
        <TimerBar
          since={t.since}
          title={t.task.title || 'Untitled'}
          tag={screen.key(t.task)}
          size={wide ? 'sm' : 'md'}
          onopen={() => (screen.ui.open = t.task.id)}
          onstop={() => stopTask(screen.session.replica, t.task.id, screen.session.replica.clock.now())}
        />
        {#if !wide && i === 0 && timers.length > 1}
          <Button
            variant="ghost"
            aria-expanded={more}
            label={more ? 'Show only the newest timer' : `Show ${timers.length - 1} more running`}
            onclick={() => (more = !more)}
          >
            {more ? 'Less' : `+${timers.length - 1}`}
          </Button>
        {/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    gap: var(--mica-space-1);
  }

  .row > :global(.mica-timer-bar) {
    flex: 1;
  }

  .timers {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-1);
  }
</style>
