<script lang="ts">
  // One space's week: time tracked, the rest of the plan, and his hours
  // for it. Over his hours it turns red and says by how much; it never
  // stops anything. With no hours set it says so and offers to set them.
  import { Button, CapacityMeter, formatDuration } from 'mica';
  import type { Screen } from '../lib/screen.svelte';

  let { screen, spaceId, size = 'md' }: { screen: Screen; spaceId: string; size?: 'sm' | 'md' } = $props();
  const week = $derived(screen.weeks.get(spaceId));
  const space = $derived(screen.session.replica.spaces.get(spaceId));
  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  /** What the plan leaves out because it has no length yet. */
  const missing = $derived(
    [
      week?.unestimated ? `${plural(week.unestimated, 'planned task', 'planned tasks')} without an estimate` : '',
      week?.habitsWithoutMinutes ? `${plural(week.habitsWithoutMinutes, 'habit', 'habits')} without minutes` : '',
    ]
      .filter(Boolean)
      .join(' · '),
  );
</script>

{#if week && space}
  <div class="week" data-space={spaceId}>
    <CapacityMeter
      {size}
      label={space.name}
      value={week.tracked}
      planned={Math.max(week.planned, week.tracked)}
      limit={week.hours ?? undefined}
      format={(m) => formatDuration(m)}
      labels={{ unset: 'No hours set' }}
    />
    {#if missing}<p class="missing">{missing}</p>{/if}
    <div class="set">
      <Button variant="ghost" size="sm" onclick={() => (screen.ui.hours = spaceId)}>
        {week.hours === null ? 'Set your hours' : 'Change hours'}
      </Button>
    </div>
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
    font: var(--mica-type-small);
    color: var(--mica-text-3);
  }

  .set {
    display: flex;
  }
</style>
