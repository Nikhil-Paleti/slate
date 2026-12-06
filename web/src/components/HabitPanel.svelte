<script lang="ts">
  // A habit's panel: its name, schedule and notes, the streaks, and a year
  // of days as a heat-map to fill in or skip any day that has passed.
  import { Panel } from 'mica';
  import { editHabit } from '../lib/actions';
  import { checkIn, checkinId, grid, habitStats, monthLabels, scheduleText, tap, weekday } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import type { Habit, Schedule } from '../lib/types';
  import { projectColor } from '../lib/view';
  import HabitRing from './icons/HabitRing.svelte';

  let { screen, habit }: { screen: Screen; habit: Habit } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);
  const DAY_NAMES = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

  const st = $derived(habitStats(replica, habit, screen.day));
  const weeks = $derived(grid(screen.day));
  const months = $derived(monthLabels(weeks));
  const space = $derived(screen.spaces.find((s) => s.id === habit.space_id)?.name ?? '');
  const often = $derived('per_week' in habit.schedule ? String(habit.schedule.per_week) : 'days' in habit.schedule ? 'days' : 'day');
  const setDays = $derived('days' in habit.schedule ? habit.schedule.days : []);
  let panel: HTMLElement | undefined = $state();

  $effect(() => {
    void habit.id;
    panel?.focus({ preventScroll: true });
  });

  function close() {
    ui.habit = null;
  }

  function setOften(v: string) {
    const schedule: Schedule =
      v === 'day' ? { every: 'day' } : v === 'days' ? { days: [1, 2, 3, 4, 5] } : { per_week: Number(v) };
    editHabit(replica, habit, { schedule });
  }

  function toggleDay(d: number) {
    const days = setDays.includes(d) ? setDays.filter((x) => x !== d) : [...setDays, d].sort((a, b) => a - b);
    if (days.length) editHabit(replica, habit, { schedule: { days } });
  }

  function dayOf(date: string) {
    const c = replica.checkins.get(checkinId(habit.id, date));
    return c && !c.deleted ? c : null;
  }

  function onday(e: MouseEvent, date: string) {
    if (e.altKey || e.shiftKey) {
      checkIn(replica, habit, date, dayOf(date)?.skipped ? { skipped: false } : { skipped: true });
    } else tap(replica, habit, date);
  }

  function title(date: string): string {
    const c = dayOf(date);
    const when = `${DAY_NAMES[weekday(date) - 1]} ${date}`;
    if (c?.skipped) return `${when}: skipped`;
    if (c && c.count >= habit.target) return `${when}: done`;
    if (c && c.count > 0) return `${when}: ${c.count} of ${habit.target}`;
    return when;
  }

  function remove() {
    const { id, name } = habit;
    replica.edit('habit', id, { deleted: true });
    close();
    ui.say(`Deleted ${name}`, () => replica.edit('habit', id, { deleted: false }));
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    const t = e.target as HTMLElement;
    if (t.matches('input, textarea, select')) t.blur();
    else close();
    e.stopPropagation();
    e.preventDefault();
  }

  const count = (n: number, unit: string) => `${n} ${unit}${n === 1 ? '' : 's'}`;
</script>

<div class="scrim" role="presentation" onclick={close}></div>

<div
  class="sheet"
  role="dialog"
  aria-label={habit.name}
  tabindex="-1"
  style:--c={projectColor(habit.id)}
  bind:this={panel}
  {onkeydown}
>
  <Panel element="div" padded={false} onclose={close} closeLabel="Close">
    {#snippet header()}
      <button type="button" class="ring" aria-label="Tick {habit.name} for today" onclick={() => tap(replica, habit, screen.day)}>
        <HabitRing count={st.today.count} target={habit.target} skipped={st.today.skipped} size={22} />
      </button>
      <span class="where">Habit · {space}{habit.archived ? ' · archived' : ''}</span>
    {/snippet}
    {#snippet actions()}
      <span class="kbd" aria-hidden="true">esc</span>
    {/snippet}

    <div class="body">
      <input
        class="title"
        aria-label="Name"
        value={habit.name}
        onchange={(e) => {
          const n = e.currentTarget.value.trim();
          if (n) editHabit(replica, habit, { name: n });
          else e.currentTarget.value = habit.name;
        }}
        onkeydown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur();
        }}
      />

      <div class="stats">
        <div><strong>{count(st.current, st.unit)}</strong><span>Streak</span></div>
        <div><strong>{count(st.best, st.unit)}</strong><span>Best</span></div>
        <div>
          <strong>{st.rate === null ? '–' : `${Math.round(st.rate * 100)}%`}</strong><span>Last 30 days</span>
        </div>
      </div>

      <div class="map" role="group" aria-label="The last year">
        <div class="months" aria-hidden="true">
          {#each months as m, i (i)}<span>{m}</span>{/each}
        </div>
        <div class="cols">
          {#each weeks as week, w (w)}
            <div class="col">
              {#each week as date, d (d)}
                {#if date}
                  {@const c = dayOf(date)}
                  <button
                    type="button"
                    class="cell"
                    class:done={c !== null && c.count >= habit.target}
                    class:some={c !== null && c.count > 0 && c.count < habit.target}
                    class:skipped={c?.skipped}
                    class:today={date === screen.day}
                    title={title(date)}
                    aria-label={title(date)}
                    onclick={(e) => onday(e, date)}
                  ></button>
                {:else}
                  <span class="cell none"></span>
                {/if}
              {/each}
            </div>
          {/each}
        </div>
        <p class="hint">Click a day to tick it, Alt-click to skip it.</p>
      </div>

      <div class="props">
        <label for="h-often">How often</label>
        <select id="h-often" value={often} onchange={(e) => setOften(e.currentTarget.value)}>
          <option value="day">Every day</option>
          <option value="days">On set days</option>
          {#each [1, 2, 3, 4, 5, 6] as n (n)}<option value={String(n)}>{n}× a week</option>{/each}
        </select>
        <label for="h-target">Times a day</label>
        <input
          id="h-target"
          type="number"
          min="1"
          max="99"
          value={habit.target}
          onchange={(e) => {
            const n = Math.round(Number(e.currentTarget.value));
            if (n >= 1 && n <= 99) editHabit(replica, habit, { target: n });
            else e.currentTarget.value = String(habit.target);
          }}
        />
        {#if often === 'days'}
          <span class="lab">Days</span>
          <div class="days" role="group" aria-label="Days">
            {#each DAY_NAMES as d, i (d)}
              <button type="button" class:on={setDays.includes(i + 1)} aria-pressed={setDays.includes(i + 1)} onclick={() => toggleDay(i + 1)}>
                {d}
              </button>
            {/each}
          </div>
        {/if}
        <label for="h-starts">Counting from</label>
        <input
          id="h-starts"
          type="date"
          value={habit.starts ?? ''}
          max={screen.day}
          onchange={(e) => editHabit(replica, habit, { starts: e.currentTarget.value || null })}
        />
      </div>
      <p class="sched">{scheduleText(habit)}</p>

      <textarea
        class="notes"
        aria-label="Notes"
        placeholder="Notes: why this habit, what counts"
        value={habit.notes}
        onchange={(e) => editHabit(replica, habit, { notes: e.currentTarget.value })}
      ></textarea>

      <div class="foot">
        <button type="button" class="pill" onclick={() => editHabit(replica, habit, { archived: !habit.archived })}>
          {habit.archived ? 'Bring back' : 'Archive'}
        </button>
        <button type="button" class="pill danger" onclick={remove}>Delete</button>
      </div>
    </div>
  </Panel>
</div>

<style>
  .scrim {
    position: absolute;
    inset: 0;
    background: var(--mica-scrim);
    z-index: var(--mica-z-panel);
  }

  /* Places the panel; mica's Panel draws the solid surface, the header and
     the close button. */
  .sheet {
    position: absolute;
    top: var(--mica-space-3);
    right: var(--mica-space-3);
    bottom: var(--mica-space-3);
    width: min(var(--panel-width), calc(100% - 2 * var(--mica-space-3)));
    display: flex;
    flex-direction: column;
    border-radius: var(--mica-radius-xl);
    box-shadow: var(--mica-shadow-lg);
    z-index: var(--mica-z-panel);
    outline: none;
    animation: slide var(--mica-duration-slow) var(--mica-ease-out);
  }

  .sheet > :global(.panel) {
    flex: 1;
  }

  @keyframes slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
  }

  .ring {
    display: grid;
    place-items: center;
  }

  .where {
    font-size: 12px;
    color: var(--mica-text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .body {
    padding: var(--mica-space-4) var(--mica-space-5) var(--mica-space-6);
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .title {
    padding: 2px 0;
    border: 0;
    background: none;
    font-size: var(--mica-font-size-2xl);
    font-weight: 600;
    letter-spacing: -0.01em;
    color: var(--mica-text);
    outline: none;
  }

  .title:focus-visible {
    box-shadow: 0 2px 0 var(--mica-accent);
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }

  .stats div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 12px;
    border-radius: var(--mica-radius-md);
    background: var(--mica-gray-3);
  }

  .stats strong {
    font-size: var(--mica-font-size-lg);
  }

  .stats span,
  .hint,
  .sched {
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-2);
  }

  .map {
    display: flex;
    flex-direction: column;
    gap: 3px;
    overflow-x: auto;
  }

  .months,
  .cols {
    display: grid;
    grid-template-columns: repeat(53, 9px);
    gap: 1px;
  }

  .months span {
    font-size: 9px;
    color: var(--mica-text-2);
    white-space: nowrap;
  }

  .col {
    display: grid;
    grid-template-rows: repeat(7, 9px);
    gap: 1px;
  }

  .cell {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    background: var(--mica-gray-3);
    padding: 0;
  }

  .cell.none {
    background: transparent;
  }

  .cell.some {
    background: color-mix(in srgb, var(--c) 40%, transparent);
  }

  .cell.done {
    background: var(--c);
  }

  .cell.skipped {
    background: var(--mica-gray-5);
  }

  .cell.today {
    box-shadow: 0 0 0 1px var(--mica-text);
  }

  .props {
    display: grid;
    grid-template-columns: 100px minmax(0, 1fr);
    gap: 8px 10px;
    align-items: center;
    font-size: 13px;
  }

  .props label,
  .lab {
    color: var(--mica-text-2);
  }

  .props input,
  .props select {
    padding: 5px 8px;
    border-radius: var(--mica-radius-sm);
    border: 1px solid var(--mica-line);
    background: var(--mica-raised);
    color: var(--mica-text);
    font: 13px var(--mica-font-sans);
    justify-self: start;
  }

  .days {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }

  .days button {
    padding: 3px 8px;
    border-radius: var(--mica-radius-sm);
    font-size: var(--mica-font-size-sm);
    background: var(--mica-gray-3);
    color: var(--mica-text-2);
  }

  .days button.on {
    background: var(--mica-accent);
    color: var(--mica-on-accent);
  }

  .sched {
    margin-top: -8px;
  }

  .notes {
    min-height: 90px;
    padding: 8px 10px;
    border-radius: var(--mica-radius-md);
    border: 1px solid var(--mica-line);
    background: var(--mica-raised);
    color: var(--mica-text);
    font: var(--mica-font-size-md) var(--mica-font-sans);
    resize: vertical;
  }

  .foot {
    display: flex;
    gap: 8px;
  }

  .pill {
    font-size: 12px;
    color: var(--mica-text-2);
    padding: 5px 10px;
    border-radius: 7px;
    background: var(--mica-gray-3);
  }

  .danger {
    color: var(--mica-danger-text);
  }
</style>
