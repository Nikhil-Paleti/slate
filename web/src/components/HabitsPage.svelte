<script lang="ts">
  // Habits in the space: a ring to tick today and the streak. A habit's
  // panel has its year, to fill in a day that was missed. New habit adds one.
  import {
    Button,
    Dialog,
    EmptyState,
    ListGroup,
    ListRow,
    PageHeader,
    ProgressRing,
    Select,
    TextField,
    ToggleButton,
  } from 'mica';
  import { createHabit } from '../lib/actions';
  import { OFTEN_OPTIONS, scheduleText, tap } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import type { Schedule } from '../lib/types';
  import { projectColor } from '../lib/view';

  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const replica = $derived(screen.session.replica);
  const spaceId = $derived(screen.space !== 'all' ? screen.space : null);
  const DAY_NAMES = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

  const archived = $derived(
    [...replica.habits.values()]
      .filter((h) => !h.deleted && h.archived && (spaceId === null || h.space_id === spaceId))
      .sort((a, b) => a.name.localeCompare(b.name)),
  );

  let adding = $state(false);
  // New habit from anywhere (the sidebar's New menu, a shortcut) lands here.
  $effect(() => {
    if (screen.ui.creating !== 'habit') return;
    screen.ui.creating = null;
    adding = true;
  });
  const uid = $props.id();
  const formId = `${uid}-new`;
  let name = $state('');
  /** `day`, `days`, or a number of days a week. */
  let often = $state('day');
  let days = $state<number[]>([1, 2, 3, 4, 5]);
  let target = $state('1');
  /** In all spaces, the space the new habit goes to. */
  let chosenSpace = $state<string | undefined>();
  const addTo = $derived(spaceId ?? chosenSpace ?? screen.spaces[0]?.id);
  const spaceOptions = $derived(screen.spaces.map((s) => ({ value: s.id, label: s.name })));

  function schedule(): Schedule | null {
    if (often === 'day') return { every: 'day' };
    if (often === 'days') return days.length ? { days: [...days].sort((a, b) => a - b) } : null;
    return { per_week: Number(often) };
  }

  function add(e: SubmitEvent) {
    e.preventDefault();
    const s = schedule();
    if (!addTo || !s) return;
    if (createHabit(replica, addTo, name, s, Number(target), screen.day, screen.habits)) {
      name = '';
      often = 'day';
      target = '1';
      adding = false;
    }
  }

  function toggleDay(d: number) {
    days = days.includes(d) ? days.filter((x) => x !== d) : [...days, d];
  }

  const streak = (n: number, unit: string) => (n ? `${n} ${unit}${n === 1 ? '' : 's'}` : 'No streak');
</script>

{#snippet newHabit()}
  <Button variant="primary" onclick={() => (adding = true)}>New habit</Button>
{/snippet}

<main class="habits" class:phone>
  <PageHeader title="Habits" breadcrumb={[{ label: screen.spaceName }]}>
    {#snippet actions()}
      {#if screen.spaces.length}
        <Button onclick={() => (adding = true)}>New habit</Button>
      {/if}
    {/snippet}
  </PageHeader>

  <Dialog bind:open={adding} title="New habit" size="sm">
    <form id={formId} class="add" onsubmit={add}>
      <TextField label="Habit name" placeholder="Read" bind:value={name} autofocus />
      {#if !spaceId}
        <div class="field">
          <label class="label" for="{formId}-space">Space</label>
          <Select id="{formId}-space" label="Space" options={spaceOptions} value={addTo} onchange={(v) => (chosenSpace = v)} />
        </div>
      {/if}
      <div class="field">
        <label class="label" for="{formId}-often">How often</label>
        <Select id="{formId}-often" label="How often" options={OFTEN_OPTIONS} bind:value={often} />
      </div>
      {#if often === 'days'}
        <div class="field">
          <span class="label" id="{formId}-days">Days</span>
          <div class="days" role="group" aria-labelledby="{formId}-days">
            {#each DAY_NAMES as d, i (d)}
              <ToggleButton size="sm" pressed={days.includes(i + 1)} onchange={() => toggleDay(i + 1)}>{d}</ToggleButton>
            {/each}
          </div>
        </div>
      {/if}
      <TextField label="Times a day" type="number" min="1" max="99" bind:value={target} />
    </form>
    {#snippet footer()}
      <Button onclick={() => (adding = false)}>Cancel</Button>
      <Button variant="primary" type="submit" form={formId} disabled={!name.trim() || !schedule()}>Create habit</Button>
    {/snippet}
  </Dialog>

  {#if screen.habits.length}
    <ul class="rows">
      {#each screen.habits as h (h.id)}
        {@const st = screen.habitStats.get(h.id)}
        {@const t = st?.today}
        <ListRow
          class="habit"
          size={phone ? 'md' : 'sm'}
          selected={screen.ui.habit === h.id}
          muted={!!t && !t.due && !t.done}
          onclick={() => (screen.ui.habit = h.id)}
        >
          {#snippet leading()}
            <Button
              class="ring"
              variant="ghost"
              size={phone ? 'lg' : 'sm'}
              label="{h.name}: {t?.done ? 'done today' : 'tick for today'}"
              onclick={() => tap(replica, h, screen.day)}
            >
              {#snippet icon()}
                <ProgressRing value={t?.count ?? 0} max={h.target} color={projectColor(h.id)} size={phone ? 20 : 16} />
              {/snippet}
            </Button>
          {/snippet}
          {h.name}
          {#snippet description()}
            {scheduleText(h)}
            {#if h.target > 1}· {t?.count ?? 0} of {h.target} today{/if}
            {#if t?.skipped}· skipped today{/if}
            {#if 'per_week' in h.schedule}· {st?.weekDone ?? 0} of {h.schedule.per_week} this week{/if}
            {#if screen.space === 'all'}· {screen.spaces.find((s) => s.id === h.space_id)?.name ?? ''}{/if}
          {/snippet}
          {#snippet end()}
            <span class="streak" class:on={(st?.current ?? 0) > 0}>{streak(st?.current ?? 0, st?.unit ?? 'day')}</span>
          {/snippet}
        </ListRow>
      {/each}
    </ul>
  {/if}
  {#if !screen.habits.length}
    <EmptyState
      title="No habits yet"
      description="Something to do every day or week, with a streak to keep."
      action={screen.spaces.length ? newHabit : undefined}
    />
  {/if}
  {#if archived.length}
    <ListGroup title="Archived" count={archived.length} collapsed>
      {#each archived as h (h.id)}
        <ListRow size="sm" muted selected={screen.ui.habit === h.id} onclick={() => (screen.ui.habit = h.id)}>{h.name}</ListRow>
      {/each}
    </ListGroup>
  {/if}
  {#if screen.habits.length}
    <p class="hint">
      {phone ? 'Tap a ring to tick today.' : 'Click a ring to tick today.'} Open a habit for other days.
      A day runs until 4 AM.
    </p>
  {/if}
</main>

<style>
  .habits {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
  }

  .add,
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-3);
  }

  .field {
    gap: 6px;
  }

  .label {
    font: var(--mica-type-label);
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
  }

  .days {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-1);
  }

  .rows {
    list-style: none;
    padding: 0 var(--mica-space-3) var(--mica-space-2);
  }

  .phone .rows {
    padding-bottom: 96px;
  }

  .streak {
    font: var(--mica-type-small);
    color: var(--mica-text-2);
    font-variant-numeric: tabular-nums;
  }

  .streak.on {
    color: var(--mica-text);
  }

  .hint {
    padding: var(--mica-space-1) var(--mica-space-5) var(--mica-space-3);
    font: var(--mica-type-caption);
    color: var(--mica-text-2);
  }
</style>
