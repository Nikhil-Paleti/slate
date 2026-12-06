<script lang="ts">
  // Habits in the space: a ring to tick today, the streak, and the last
  // seven days to fill in a day that was missed. New habit adds one.
  import { createHabit } from '../lib/actions';
  import { addDays, checkIn, checkinId, scheduleText, scheduledOn, tap, weekday } from '../lib/habits';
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
  let name = $state('');
  /** `day`, `days`, or a number of days a week. */
  let often = $state('day');
  let days = $state<number[]>([1, 2, 3, 4, 5]);
  let target = $state(1);

  function schedule(): Schedule | null {
    if (often === 'day') return { every: 'day' };
    if (often === 'days') return days.length ? { days: [...days].sort((a, b) => a - b) } : null;
    return { per_week: Number(often) };
  }

  function add(e: SubmitEvent) {
    e.preventDefault();
    const s = schedule();
    if (!spaceId || !s) return;
    if (createHabit(replica, spaceId, name, s, target, screen.day, screen.habits)) {
      name = '';
      often = 'day';
      target = 1;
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

<main class="habits" class:phone>
  <header>
    <h1><span class="crumb">{screen.spaceName} ›</span> Habits</h1>
    {#if spaceId}
      <button type="button" class="new" onclick={() => (adding = true)}>New habit</button>
    {/if}
  </header>

  {#if adding}
    <form class="add" onsubmit={add}>
      <!-- svelte-ignore a11y_autofocus -->
      <input
        bind:value={name}
        class="name-in"
        aria-label="Habit name"
        placeholder="Habit, like Read"
        autofocus
        onkeydown={(e) => {
          if (e.key === 'Escape') {
            e.stopPropagation();
            adding = false;
          }
        }}
      />
      <select value={often} aria-label="How often" onchange={(e) => (often = e.currentTarget.value)}>
        <option value="day">Every day</option>
        <option value="days">On set days</option>
        {#each [1, 2, 3, 4, 5, 6] as n (n)}<option value={String(n)}>{n}× a week</option>{/each}
      </select>
      <label class="target">
        <input type="number" min="1" max="99" bind:value={target} aria-label="Times a day" />× a day
      </label>
      <button type="submit" disabled={!name.trim() || !schedule()}>Add</button>
      <button type="button" class="cancel" onclick={() => (adding = false)}>Cancel</button>
      {#if often === 'days'}
        <div class="days" role="group" aria-label="Days">
          {#each DAY_NAMES as d, i (d)}
            <button type="button" class:on={days.includes(i + 1)} aria-pressed={days.includes(i + 1)} onclick={() => toggleDay(i + 1)}>
              {d}
            </button>
          {/each}
        </div>
      {/if}
    </form>
  {/if}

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
    {:else}
      <p class="empty">
        {spaceId ? 'No habits here yet. Add one to start a streak.' : 'No habits yet. Pick a space to add one.'}
      </p>
    {/each}
  </ul>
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

  header {
    display: flex;
    align-items: center;
    gap: var(--mica-space-3);
    padding: 16px 20px 10px;
  }

  h1 {
    flex: 1;
    font-size: var(--mica-font-size-lg);
    font-weight: 600;
  }

  .crumb {
    color: var(--mica-text-2);
    font-weight: 500;
  }

  .new,
  .add button[type='submit'] {
    padding: 5px 12px;
    border-radius: var(--mica-radius-md);
    font-size: var(--mica-font-size-sm);
    font-weight: 500;
    background: var(--mica-accent);
    color: var(--mica-on-accent);
  }

  .add {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 0 20px 12px;
  }

  .add input,
  .add select {
    padding: 6px 10px;
    border-radius: var(--mica-radius-md);
    border: 1px solid var(--mica-line);
    background: var(--mica-raised);
    color: var(--mica-text);
    font: var(--mica-font-size-md) var(--mica-font-sans);
  }

  .name-in {
    flex: 1;
    min-width: 160px;
  }

  .target {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
  }

  .target input {
    width: 58px;
  }

  .add button:disabled {
    opacity: 0.45;
  }

  .add .cancel {
    padding: 5px 12px;
    border-radius: var(--mica-radius-md);
    font-size: var(--mica-font-size-sm);
    background: var(--mica-gray-3);
    color: var(--mica-text);
  }

  .days {
    flex-basis: 100%;
    display: flex;
    gap: 4px;
  }

  .days button {
    padding: 4px 9px;
    border-radius: var(--mica-radius-sm);
    font-size: var(--mica-font-size-sm);
    background: var(--mica-gray-3);
    color: var(--mica-text-2);
  }

  .days button.on {
    background: var(--mica-accent);
    color: var(--mica-on-accent);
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

  .empty,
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
