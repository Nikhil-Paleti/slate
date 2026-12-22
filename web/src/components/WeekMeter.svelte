<script lang="ts">
  // The week for one space, or for all of them added up: time tracked, the
  // rest of the plan, and his hours. Time agents' timers ran shows apart
  // from his own. Over his hours it turns red and says by
  // how much; it never stops anything. Hours are set in Settings; with none
  // set it says so and offers to open Settings.
  import { Button, CapacityMeter, formatDuration } from 'mica';
  import type { Screen } from '../lib/screen.svelte';

  let {
    screen,
    spaceIds,
    label,
    size = 'md',
  }: { screen: Screen; spaceIds: string[]; label: string; size?: 'sm' | 'md' } = $props();
  const weeks = $derived(spaceIds.flatMap((id) => screen.weeks.get(id) ?? []));
  const sum = (pick: (w: (typeof weeks)[number]) => number) => weeks.reduce((n, w) => n + pick(w), 0);
  const tracked = $derived(sum((w) => w.tracked));
  /** The part of it agents' timers ran. */
  const agents = $derived(sum((w) => w.agentTracked));
  const planned = $derived(sum((w) => w.planned));
  /** His hours across these spaces; none until at least one has hours. */
  const hours = $derived(weeks.some((w) => w.hours !== null) ? sum((w) => w.hours ?? 0) : null);
  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  /** What the plan leaves out because it has no length yet. */
  const missing = $derived.by(() => {
    const tasks = sum((w) => w.unestimated);
    const habits = sum((w) => w.habitsWithoutMinutes);
    return [
      tasks ? `${plural(tasks, 'planned task', 'planned tasks')} without an estimate` : '',
      habits ? `${plural(habits, 'habit', 'habits')} without minutes` : '',
    ]
      .filter(Boolean)
      .join(' · ');
  });
</script>

{#if weeks.length}
  <div class="week" data-spaces={spaceIds.join(' ')}>
    <CapacityMeter
      {size}
      {label}
      value={tracked}
      planned={Math.max(planned, tracked)}
      limit={hours ?? undefined}
      format={(m) => formatDuration(m)}
      labels={{ unset: 'No hours set' }}
    />
    {#if agents}
      <p class="missing split">You {formatDuration(tracked - agents)} · Agents {formatDuration(agents)}</p>
    {/if}
    {#if missing}<p class="missing">{missing}</p>{/if}
    {#if hours === null}
      <div class="set">
        <Button variant="ghost" size="sm" onclick={() => (screen.ui.settings = 'spaces')}>Set your hours</Button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .week {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-1);
  }

  .missing {
    margin: 0;
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
  }

  /* The button's words, not its clear edge, line up with the text above. */
  .set {
    display: flex;
    margin-left: calc(-1 * var(--mica-space-3));
  }
</style>
