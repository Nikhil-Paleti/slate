<script lang="ts">
  // A habit's panel: its name, schedule and notes, the streaks, and a year
  // of days as a heat-map to fill in or skip any day that has passed.
  import {
    Button,
    DateField,
    Panel,
    ProgressRing,
    Select,
    TextField,
    ToggleButton,
    YearGrid,
    fromISODate,
    type YearDay,
  } from 'mica';
  import { editHabit } from '../lib/actions';
  import { OFTEN_OPTIONS, checkIn, checkinId, habitStats, scheduleText, tap } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import type { Habit, Schedule } from '../lib/types';
  import { projectColor } from '../lib/view';

  let { screen, habit }: { screen: Screen; habit: Habit } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);
  const DAY_NAMES = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

  const st = $derived(habitStats(replica, habit, screen.day));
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

  /** A click (or Enter) ticks the day; with Alt or Shift it skips it (or clears the skip). */
  function onday(date: string, e: MouseEvent | KeyboardEvent) {
    if (e.altKey || e.shiftKey) {
      checkIn(replica, habit, date, dayOf(date)?.skipped ? { skipped: false } : { skipped: true });
    } else tap(replica, habit, date);
  }

  function dayState(date: string): YearDay {
    const c = dayOf(date);
    if (c?.skipped) return 'skipped';
    if (c && c.count >= habit.target) return 'done';
    if (c && c.count > 0) return 'some';
    return 'empty';
  }

  function describe(date: string, state: YearDay): string {
    const when = fromISODate(date)!.toLocaleDateString(undefined, {
      weekday: 'short',
      month: 'short',
      day: 'numeric',
      year: 'numeric',
    });
    const c = dayOf(date);
    const how = { empty: 'not done', some: `${c?.count ?? 0} of ${habit.target}`, done: 'done', skipped: 'skipped' }[state];
    return `${when}: ${how}`;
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
    if (t.matches('input, textarea')) t.blur();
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
  bind:this={panel}
  {onkeydown}
>
  <Panel element="div" padded={false} onclose={close} closeLabel="Close">
    {#snippet header()}
      <Button variant="ghost" size="sm" label="Tick {habit.name} for today" onclick={() => tap(replica, habit, screen.day)}>
        {#snippet icon()}
          <ProgressRing value={st.today.count} max={habit.target} color={projectColor(habit.id)} size={16} />
        {/snippet}
      </Button>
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

      <section class="group">
        <div class="stats">
          <div><strong>{count(st.current, st.unit)}</strong><span>Streak</span></div>
          <div><strong>{count(st.best, st.unit)}</strong><span>Best</span></div>
          <div>
            <strong>{st.rate === null ? '–' : `${Math.round(st.rate * 100)}%`}</strong><span>Last 30 days</span>
          </div>
        </div>
        <div class="map">
          <YearGrid
            label="{habit.name}, the last year"
            day={dayState}
            today={screen.day}
            color={projectColor(habit.id)}
            {describe}
            onselect={onday}
          />
        </div>
        <p class="hint">Click a day to tick it, Alt-click to skip it.</p>
      </section>

      <section class="group">
        <div class="row">
          <div class="field">
            <label class="label" for="h-often">How often</label>
            <Select id="h-often" label="How often" options={OFTEN_OPTIONS} value={often} onchange={setOften} />
          </div>
          <TextField
            id="h-target"
            label="Times a day"
            type="number"
            min="1"
            max="99"
            value={String(habit.target)}
            onchange={(e: Event & { currentTarget: HTMLInputElement }) => {
              const n = Math.round(Number(e.currentTarget.value));
              if (n >= 1 && n <= 99) editHabit(replica, habit, { target: n });
              else e.currentTarget.value = String(habit.target);
            }}
          />
        </div>
        {#if often === 'days'}
          <div class="field">
            <span class="label" id="h-days">Days</span>
            <div class="days" role="group" aria-labelledby="h-days">
              {#each DAY_NAMES as d, i (d)}
                <!-- The last day left can't be turned off. -->
                <ToggleButton
                  size="sm"
                  pressed={setDays.includes(i + 1)}
                  disabled={setDays.length === 1 && setDays.includes(i + 1)}
                  onclick={() => toggleDay(i + 1)}
                >
                  {d}
                </ToggleButton>
              {/each}
            </div>
          </div>
        {/if}
        <div class="field">
          <label class="label" for="h-starts">Counting from</label>
          <DateField
            id="h-starts"
            label="Counting from"
            value={habit.starts ?? undefined}
            max={screen.day}
            weekStart={1}
            onchange={(v) => editHabit(replica, habit, { starts: v ?? null })}
          />
        </div>
        <p class="hint">{scheduleText(habit)}</p>
      </section>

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

  .where {
    font: var(--mica-type-small);
    color: var(--mica-text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .body {
    padding: var(--mica-space-4) var(--mica-space-5) var(--mica-space-6);
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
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

  .group,
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-2);
  }

  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 120px;
    gap: var(--mica-space-3);
    align-items: end;
  }

  .label {
    font: var(--mica-type-label);
    font-size: var(--mica-font-size-sm);
    color: var(--mica-text-2);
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

  .stats span {
    font-size: var(--mica-font-size-xs);
    color: var(--mica-text-2);
  }

  .hint {
    font: var(--mica-type-caption);
    color: var(--mica-text-2);
  }

  .map {
    overflow-x: auto;
  }

  .days {
    display: flex;
    gap: var(--mica-space-1);
    flex-wrap: wrap;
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
