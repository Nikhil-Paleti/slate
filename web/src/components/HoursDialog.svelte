<script lang="ts">
  // A space's hours: how long he has for it in a week, and how long his
  // working day is there, so an estimate of "2d" means something. Both are
  // his settings: empty until he sets them, and clearing one empties it.
  import { Button, Dialog, DurationPicker } from 'mica';
  import type { Screen } from '../lib/screen.svelte';

  let { screen, spaceId }: { screen: Screen; spaceId: string } = $props();
  const replica = $derived(screen.session.replica);
  const space = $derived(replica.spaces.get(spaceId));

  /** The most each can be, as the server checks them. */
  const WEEK_MIN = 7 * 24 * 60;
  const DAY_MIN = 24 * 60;

  let open = $state(true);
  let weekError = $state('');
  let dayError = $state('');

  function close() {
    screen.ui.hours = null;
  }

  function setWeek(v: number | undefined) {
    weekError = v !== undefined && v > WEEK_MIN ? 'A week has 168 hours.' : '';
    if (!weekError) replica.edit('space', spaceId, { weekly_min: v ?? null });
  }

  function setDay(v: number | undefined) {
    dayError = v !== undefined && v > DAY_MIN ? 'A day has 24 hours.' : '';
    if (!dayError) replica.edit('space', spaceId, { day_min: v || null });
  }
</script>

<Dialog bind:open title="Hours for {space?.name ?? 'this space'}" size="sm" onclose={close}>
  <div class="fields">
    <DurationPicker
      label="Hours a week"
      value={space?.weekly_min ?? undefined}
      presets={[600, 1200, 1800, 2400]}
      dayMinutes={0}
      placeholder="40h"
      description="The week meter measures what you plan against these. Going over warns you; nothing stops you."
      error={weekError || undefined}
      onchange={setWeek}
    />
    <DurationPicker
      label="Length of a day"
      value={space?.day_min ?? undefined}
      presets={[360, 420, 480, 540]}
      dayMinutes={0}
      placeholder="8h"
      description="So an estimate can be given in days, like 2d. Until it's set, estimates take hours."
      error={dayError || undefined}
      onchange={setDay}
    />
  </div>
  {#snippet footer()}
    <Button variant="primary" onclick={() => (open = false)}>Done</Button>
  {/snippet}
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-5);
  }
</style>
