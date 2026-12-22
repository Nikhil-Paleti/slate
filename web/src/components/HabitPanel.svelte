<script lang="ts">
  // A habit's panel: its name, schedule and notes, the streak, and a month
  // calendar to fill in or skip any day that has passed.
  import {
    ConfirmDialog,
    Button,
    DateField,
    DurationPicker,
    Field,
    Icon,
    IconChip,
    iconPath,
    Kbd,
    MonthGrid,
    ProgressRing,
    Select,
    SidePanel,
    Stat,
    Subhead,
    TextField,
    ToggleButton,
    ToggleGroup,
    WeekdayBars,
    formatDuration,
    type GridDay,
  } from 'mica';
  import { editHabit } from '../lib/actions';
  import { hasPointer } from '../lib/keyboard.svelte';
  import {
    COLOR_OPTIONS,
    HABIT_ICONS,
    OFTEN_OPTIONS,
    checkIn,
    checkinId,
    dayMark,
    dayName,
    habitHue,
    habitStats,
    scheduleText,
    tap,
    weekdayRates,
  } from '../lib/habits';
  import { interestOptions, setInterest } from '../lib/interests';
  import { focusPanel } from '../lib/panel';
  import type { Screen } from '../lib/screen.svelte';
  import type { Habit, Schedule } from '../lib/types';
  import { sessions } from '../lib/week';

  let { screen, habit }: { screen: Screen; habit: Habit } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);
  const DAY_NAMES = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

  const st = $derived(habitStats(replica, habit, screen.day));
  const weekdays = $derived(weekdayRates(replica, habit, screen.day));
  const space = $derived(screen.spaces.find((s) => s.id === habit.space_id)?.name ?? '');
  const often = $derived('per_week' in habit.schedule ? String(habit.schedule.per_week) : 'days' in habit.schedule ? 'days' : 'day');
  const setDays = $derived('days' in habit.schedule ? habit.schedule.days : []);
  let body: HTMLElement | undefined = $state();
  /** The panel closes itself (Escape, the scrim, its close button); the habit goes once it has gone. */
  let open = $state(true);
  let minutesError = $state('');
  /** Delete asks first: a habit takes its check-ins with it. */
  let confirming = $state(false);

  // The panel takes focus when it opens, and again on another habit (beside the list, only if it had it).
  $effect(() => {
    void habit.id;
    open = true;
    focusPanel(body);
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

  /** Alt or Shift held as a day is pressed: the press skips instead of ticking. */
  let second = false;
  const note = (e: PointerEvent | KeyboardEvent) => (second = e.altKey || e.shiftKey);

  /** Skip days: taps skip a day (or clear its skip) instead of ticking it, for touch screens with no Alt key. */
  let skipping = $state(false);

  /** A click (or Enter) ticks the day; with Alt or Shift, or with Skip days on, it skips it (or clears the skip). */
  function onday(date: string) {
    const skip = second || skipping;
    second = false;
    if (skip) {
      checkIn(replica, habit, date, dayOf(date)?.skipped ? { skipped: false } : { skipped: true });
    } else tap(replica, habit, date);
  }

  const dayState = (date: string) => dayMark(replica, habit, date);
  const describeDay = (d: GridDay) => dayName(replica, habit, d.date, d.level);

  function remove() {
    const { id, name } = habit;
    replica.edit('habit', id, { deleted: true });
    close();
    ui.say(`Deleted ${name}`, () => replica.edit('habit', id, { deleted: false }));
  }

  // Escape in a field leaves the field; anywhere else the sheet closes on it.
  function onkeydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (e.key !== 'Escape' || !t.matches('input, textarea')) return;
    t.blur();
    e.stopPropagation();
    e.preventDefault();
  }

  const units = (n: number, unit: string) => `${unit}${n === 1 ? '' : 's'}`;
  const icon = $derived(habit.icon && iconPath(habit.icon) ? habit.icon : undefined);
  const ICON_ITEMS = HABIT_ICONS.map((i) => ({ value: i, label: i[0]!.toUpperCase() + i.slice(1), icon: i }));
</script>

<SidePanel
  bind:open
  label={habit.name}
  width="var(--panel-width)"
  fullscreenBelow={760}
  padded={false}
  class="habit-panel"
  onclose={() => {
    if (ui.habit === habit.id) close();
  }}
>
  {#snippet header()}
    <IconChip {icon} color={habitHue(habit)} size="sm">
      {#if !icon}{habit.name.trim().slice(0, 1).toUpperCase()}{/if}
    </IconChip>
    <span class="where">Habit · {space}{habit.archived ? ' · archived' : ''}</span>
  {/snippet}
  {#snippet actions()}
    <!-- Esc closes the panel; a touch screen has no Esc key to press. -->
    {#if hasPointer()}<span aria-hidden="true"><Kbd keys="esc" variant="outline" /></span>{/if}
  {/snippet}

  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="body" bind:this={body} {onkeydown}>
    <TextField
      label="Name"
      size="lg"
      value={habit.name}
      onchange={(e: Event & { currentTarget: HTMLInputElement }) => {
        const n = e.currentTarget.value.trim();
        if (n) editHabit(replica, habit, { name: n });
        else e.currentTarget.value = habit.name;
      }}
      onkeydown={(e: KeyboardEvent & { currentTarget: HTMLInputElement }) => {
        if (e.key === 'Enter') e.currentTarget.blur();
      }}
    />

    <section class="group">
      <div class="stats">
        <Stat label="Streak" value={st.current} unit={units(st.current, st.unit)}>
          {#snippet aside()}<span class="flame" class:on={st.current > 0}><Icon name="flame" size={20} /></span>{/snippet}
        </Stat>
        <Stat label="Best" value={st.best} unit={units(st.best, st.unit)} />
        <ProgressRing
          class="ring"
          value={st.today.count}
          max={habit.target}
          color={habitHue(habit)}
          size={44}
          doneStyle="tick"
          toggle={habit.target === 1}
          label="{habit.name}: {st.today.done ? 'done today' : 'tick for today'}"
          onpress={() => tap(replica, habit, screen.day)}
        >
          {#if !st.today.done && habit.target > 1 && st.today.count > 0}{st.today.count}{/if}
        </ProgressRing>
      </div>
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="map" onpointerdowncapture={note} onkeydowncapture={note}>
        <MonthGrid
          label="{habit.name} by day"
          weekStart={screen.weekStart}
          day={dayState}
          today={screen.day}
          color={habitHue(habit)}
          {describeDay}
          onselect={onday}
        />
      </div>
      <div class="skip">
        <ToggleButton size="sm" bind:pressed={skipping}>Skip days</ToggleButton>
        <p class="hint">
          {#if skipping}Tap a day to skip it, or to clear its skip.
          {:else if hasPointer()}Click a day to tick it, Alt-click to skip it.
          {:else}Tap a day to tick it.{/if}
        </p>
      </div>
    </section>

    {#if weekdays.some((v) => v !== null)}
      <section class="group">
        <Subhead title="By weekday" level={3} />
        <WeekdayBars label="{habit.name}, done by weekday" values={weekdays} color={habitHue(habit)} />
        <p class="hint">Share of each weekday done over the last 12 weeks.</p>
      </section>
    {/if}

    <section class="group">
      <Subhead title="Schedule" level={3} />
      <div class="row">
        <Select id="h-often" label="How often" showLabel options={OFTEN_OPTIONS} value={often} onchange={setOften} />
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
      <DurationPicker
        label="Each time takes"
        size="sm"
        presets={[10, 15, 30, 45, 60, 90]}
        value={habit.minutes ?? undefined}
        dayMinutes={0}
        description={habit.minutes === null
          ? "Until it's set, the habit isn't counted in the week."
          : `${formatDuration(sessions(habit.schedule) * habit.target * habit.minutes)} a week, as scheduled.`}
        error={minutesError || undefined}
        onchange={(v) => {
          minutesError = v !== undefined && v > 24 * 60 ? 'One time can take up to a day.' : '';
          if (!minutesError) editHabit(replica, habit, { minutes: v ?? null });
        }}
      />
      {#if often === 'days'}
        <Field label="Days" mode="group">
          {#snippet children()}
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
          {/snippet}
        </Field>
      {/if}
      <DateField
        id="h-starts"
        label="Counting from"
        showLabel
        value={habit.starts ?? undefined}
        max={screen.day}
        weekStart={screen.weekStart}
        onchange={(v) => editHabit(replica, habit, { starts: v ?? null })}
      />
      <p class="hint">{scheduleText(habit)}</p>
    </section>

    <section class="group">
      <Subhead title="Look" level={3} />
      <Select
        id="h-color"
        label="Color"
        showLabel
        options={COLOR_OPTIONS}
        value={habitHue(habit)}
        onchange={(v) => editHabit(replica, habit, { color: v })}
      />
      <Field label="Icon" mode="group">
        {#snippet children()}
          <ToggleGroup
            label="Icon"
            items={ICON_ITEMS}
            iconOnly
            size="sm"
            value={habit.icon}
            onchange={(v) => editHabit(replica, habit, { icon: typeof v === 'string' ? v : '' })}
          />
        {/snippet}
      </Field>
    </section>
    <Select
      id="h-interest"
      label="Interest"
      showLabel
      options={interestOptions(replica.interests.values(), habit.interest_id)}
      value={habit.interest_id}
      onchange={(v) => setInterest(replica, 'habit', habit, v)}
    />
    <TextField
      label="Notes"
      multiline
      placeholder="Why this habit, what counts"
      value={habit.notes}
      onchange={(e: Event & { currentTarget: HTMLTextAreaElement }) => editHabit(replica, habit, { notes: e.currentTarget.value })}
    />

    <div class="foot">
      <Button size="sm" onclick={() => editHabit(replica, habit, { archived: !habit.archived })}>
        {habit.archived ? 'Bring back' : 'Archive'}
      </Button>
      <Button size="sm" variant="danger" onclick={() => (confirming = true)}>Delete</Button>
    </div>
  </div>
</SidePanel>

<ConfirmDialog
  bind:open={confirming}
  title="Delete {habit.name}?"
  description="Its check-ins go with it."
  confirm="Delete habit"
  onconfirm={remove}
/>

<style>
  .where {
    font: var(--mica-type-body-medium);
    letter-spacing: var(--mica-tracking-body-medium);
    color: var(--mica-on-surface-variant);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* Holds the labels only screen readers get, so they scroll with the panel instead of reaching past the window. */
  .body {
    position: relative;
    padding: var(--mica-space-4) var(--mica-space-5) var(--mica-space-6);
    display: flex;
    flex-direction: column;
    gap: var(--mica-space-4);
  }

  .group {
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

  .stats {
    display: grid;
    grid-template-columns: 1fr 1fr auto;
    gap: var(--mica-space-2);
    align-items: center;
  }

  .flame {
    color: var(--mica-on-surface-variant);
  }

  .flame.on {
    color: var(--mica-label-orange-text);
  }

  .hint {
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    color: var(--mica-on-surface-variant);
  }

  .skip {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .skip .hint {
    margin: 0;
  }

  .map {
    overflow-x: auto;
  }

  .foot {
    display: flex;
    gap: var(--mica-space-2);
  }
</style>
