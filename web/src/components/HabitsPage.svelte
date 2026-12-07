<script lang="ts">
  // Habits in the space: a ring to tick today, the streak, and the last
  // seven days to fill in a day that was missed. New habit adds one.
  import { Button, Dialog, EmptyState, PageHeader, Select, TextField, ToggleButton } from 'mica';
  import { createHabit } from '../lib/actions';
  import { OFTEN_OPTIONS, addDays, checkIn, checkinId, scheduleText, scheduledOn, tap, weekday } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import type { Habit, Schedule } from '../lib/types';
  import { projectColor } from '../lib/view';
  import HabitRing from './icons/HabitRing.svelte';

  /** On a phone the last seven days are left off; a habit's panel has them all. */
  let { screen, phone = false }: { screen: Screen; phone?: boolean } = $props();
  const replica = $derived(screen.session.replica);
  const spaceId = $derived(screen.space !== 'all' ? screen.space : null);
  const DAY_NAMES = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

  const archived = $derived(
    [...replica.habits.values()]
      .filter((h) => !h.deleted && h.archived && (spaceId === null || h.space_id === spaceId))
      .sort((a, b) => a.name.localeCompare(b.name)),
  );

  /** The last seven days, oldest first. */
  const week = $derived(Array.from({ length: 7 }, (_, i) => addDays(screen.day, i - 6)));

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

  function dayOf(h: Habit, date: string) {
    const c = replica.checkins.get(checkinId(h.id, date));
    return c && !c.deleted ? c : null;
  }

  /** A click ticks the day; with Alt or Shift it skips it (or clears the skip). */
  function onday(e: MouseEvent, h: Habit, date: string) {
    if (e.altKey || e.shiftKey) {
      const c = dayOf(h, date);
      checkIn(replica, h, date, c?.skipped ? { skipped: false } : { skipped: true });
    } else tap(replica, h, date);
  }

  function dayTitle(h: Habit, date: string): string {
    const c = dayOf(h, date);
    const when = `${DAY_NAMES[weekday(date) - 1]} ${date.slice(5).replace('-', '/')}`;
    if (c?.skipped) return `${when}: skipped`;
    if (c && c.count >= h.target) return `${when}: done`;
    if (c && c.count > 0) return `${when}: ${c.count} of ${h.target}`;
    return `${when}: not done`;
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

  {#if screen.habits.length && !phone}
    <div class="head" aria-hidden="true">
      <span></span>
      {#each week as date (date)}<span class="dn" class:today={date === screen.day}>{DAY_NAMES[weekday(date) - 1]![0]}</span>{/each}
    </div>
  {/if}

  <ul>
    {#each screen.habits as h (h.id)}
      {@const st = screen.habitStats.get(h.id)}
      {@const t = st?.today}
      <li style:--c={projectColor(h.id)} class:rest={t && !t.due && !t.done}>
        <button
          type="button"
          class="ring"
          aria-label="{h.name}: {t?.done ? 'done today' : 'tick for today'}"
          aria-pressed={t?.done ?? false}
          onclick={() => tap(replica, h, screen.day)}
        >
          <HabitRing count={t?.count ?? 0} target={h.target} skipped={t?.skipped} />
        </button>
        <button type="button" class="what" onclick={() => (screen.ui.habit = h.id)}>
          <span class="name">{h.name}</span>
          <span class="sub">
            {scheduleText(h)}
            {#if 'per_week' in h.schedule}· {st?.weekDone ?? 0} of {h.schedule.per_week} this week{/if}
            {#if screen.space === 'all'}· {screen.spaces.find((s) => s.id === h.space_id)?.name ?? ''}{/if}
          </span>
        </button>
        <span class="streak" class:on={(st?.current ?? 0) > 0}>{streak(st?.current ?? 0, st?.unit ?? 'day')}</span>
        {#each phone ? [] : week as date (date)}
          {@const c = dayOf(h, date)}
          <button
            type="button"
            class="day"
            class:done={c !== null && c.count >= h.target}
            class:some={c !== null && c.count > 0 && c.count < h.target}
            class:skipped={c?.skipped}
            class:off={!scheduledOn(h.schedule, date)}
            title={dayTitle(h, date)}
            aria-label="{h.name}, {dayTitle(h, date)}"
            onclick={(e) => onday(e, h, date)}
          ></button>
        {/each}
      </li>
    {/each}
  </ul>
  {#if !screen.habits.length}
    <EmptyState
      title="No habits yet"
      description="Something to do every day or week, with a streak to keep."
      action={screen.spaces.length ? newHabit : undefined}
    />
  {/if}
  {#if archived.length}
    <details class="archived">
      <summary>Archived ({archived.length})</summary>
      {#each archived as h (h.id)}
        <button type="button" onclick={() => (screen.ui.habit = h.id)}>{h.name}</button>
      {/each}
    </details>
  {/if}
  {#if screen.habits.length}
    <p class="hint">
      {phone ? 'Tap a ring to tick today. Open a habit for other days.' : 'Click a day to tick it, Alt-click to skip it.'}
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

  ul {
    list-style: none;
    padding: 0 12px 8px;
  }

  .head,
  li {
    display: grid;
    grid-template-columns: 36px minmax(0, 1fr) 84px repeat(7, 26px);
    align-items: center;
    column-gap: 6px;
  }

  .head {
    padding: 0 20px 4px;
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-2);
  }

  .head span:first-child {
    grid-column: 1 / 4;
  }

  .dn {
    text-align: center;
  }

  .dn.today {
    color: var(--mica-text);
    font-weight: 600;
  }

  .phone li {
    grid-template-columns: 36px minmax(0, 1fr) auto;
  }

  .phone ul {
    padding-bottom: 96px;
  }

  li {
    padding: 6px 8px;
    border-radius: var(--mica-radius-md);
  }

  li:hover {
    background: var(--mica-gray-3);
  }

  li.rest .name {
    color: var(--mica-text-2);
  }

  .ring {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 50%;
  }

  .what {
    display: flex;
    flex-direction: column;
    min-width: 0;
    text-align: left;
    color: var(--mica-text);
  }

  .archived {
    padding: 4px 20px;
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
  }

  .archived summary {
    cursor: pointer;
    padding: 4px 0;
  }

  .archived button {
    display: block;
    padding: 4px 0 4px 14px;
    color: var(--mica-text-2);
  }

  .name {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-2);
  }

  .streak {
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
    text-align: right;
  }

  .streak.on {
    color: var(--mica-text);
    font-weight: 500;
  }

  .day {
    width: 18px;
    height: 18px;
    margin: auto;
    border-radius: 6px;
    background: var(--mica-gray-3);
  }

  .day.off {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--mica-line);
  }

  .day.some {
    background: color-mix(in srgb, var(--c) 40%, transparent);
  }

  .day.done {
    background: var(--c);
  }

  .day.skipped {
    background: repeating-linear-gradient(135deg, var(--mica-gray-5) 0 2px, transparent 2px 5px);
  }

  .hint {
    padding: 12px 20px;
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
  }

  .hint {
    padding-top: 4px;
    font-size: var(--mica-font-size-xs);
  }
</style>
