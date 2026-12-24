<script lang="ts">
  // A habit: its name, schedule and notes, the streak, and a month calendar
  // to fill in or skip any day that has passed. On a computer it is a page
  // over the whole window, as a task is; a phone has it in a panel.
  import {
    Badge,
    ConfirmDialog,
    Button,
    DateField,
    Field,
    Icon,
    IconChip,
    iconPath,
    Kbd,
    MonthGrid,
    PageHeader,
    ProgressRing,
    Select,
    SidePanel,
    Stat,
    Subhead,
    TextField,
    ToggleButton,
    WeekdayBars,
    type GridDay,
  } from 'mica';
  import { editHabit } from '../lib/actions';
  import { THEME } from '../lib/color';
  import { hasPointer } from '../lib/keyboard.svelte';
  import {
    HABIT_ICONS,
    OFTEN_OPTIONS,
    checkIn,
    checkinId,
    dayMark,
    dayName,
    habitStats,
    scheduleText,
    tap,
    weekdayRates,
  } from '../lib/habits';
  import { spaceOptions, setSpace } from '../lib/spaces';
  import { focusPanel } from '../lib/panel';
  import type { Screen } from '../lib/screen.svelte';
  import IconSelect from './IconSelect.svelte';
  import type { Habit, Schedule } from '../lib/types';

  let { screen, habit, page = false }: { screen: Screen; habit: Habit; page?: boolean } = $props();
  const replica = $derived(screen.session.replica);
  const ui = $derived(screen.ui);
  const DAY_NAMES = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

  const st = $derived(habitStats(replica, habit, screen.day));
  const weekdays = $derived(weekdayRates(replica, habit, screen.day));
  const often = $derived('per_week' in habit.schedule ? String(habit.schedule.per_week) : 'days' in habit.schedule ? 'days' : 'day');
  const setDays = $derived('days' in habit.schedule ? habit.schedule.days : []);
  let body: HTMLElement | undefined = $state();
  let section: HTMLElement | undefined = $state();
  /** The panel closes itself (Escape, the scrim, its close button); the habit goes once it has gone. */
  let open = $state(true);
  /** Delete asks first: a habit takes its check-ins with it. */
  let confirming = $state(false);

  // The panel or the page takes focus when it opens, and again on another habit.
  const id = $derived(habit.id);
  $effect(() => {
    void id;
    open = true;
    if (page && section) {
      section.scrollTop = 0;
      section.focus({ preventScroll: true });
    } else if (!page) focusPanel(body);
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
  /** The same, where a snippet named icon hides it. */
  const glyph = $derived(icon);
</script>

<!-- What the habit is and how it's going, in the panel or on its page. -->
{#snippet details()}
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
        <WeekdayBars label="{habit.name}, done by weekday" values={weekdays} />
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
      <IconSelect
        id="h-icon"
        icons={HABIT_ICONS}
        none="First letter"
        letter={habit.name.slice(0, 1).toUpperCase()}
        value={habit.icon}
        onchange={(icon) => editHabit(replica, habit, { icon })}
      />
    </section>
    <Select
      id="h-space"
      label="Space"
      showLabel
      options={spaceOptions(replica.spaces.values(), habit.space_id)}
      value={habit.space_id}
      onchange={(v) => setSpace(replica, 'habit', habit, v)}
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
{/snippet}

{#if page}
  <!-- Over the whole page, as a task opens: Back, Escape and the browser's Back return to the list. -->
  <section class="habit-page" aria-label="Habit: {habit.name}" tabindex="-1" bind:this={section} data-mica-page>
    <PageHeader sticky back={close} title={habit.name}>
      {#snippet icon()}
        <IconChip icon={glyph} color={THEME} size="sm">
          {#if !glyph}{habit.name.trim().slice(0, 1).toUpperCase()}{/if}
        </IconChip>
      {/snippet}
      {#snippet actions()}
        {#if habit.archived}<Badge color="gray" variant="soft">Archived</Badge>{/if}
      {/snippet}
    </PageHeader>
    <div class="column">{@render details()}</div>
  </section>
{:else}
<SidePanel
    bind:open
    label={habit.name}
    width="var(--panel-width)"
    padded={false}
    class="habit-panel"
    onclose={() => {
      if (ui.habit === habit.id) close();
    }}
  >
    {#snippet header()}
      <IconChip {icon} color={THEME} size="sm">
        {#if !icon}{habit.name.trim().slice(0, 1).toUpperCase()}{/if}
      </IconChip>
      <span class="where">Habit{habit.archived ? ' · archived' : ''}</span>
    {/snippet}
    {#snippet actions()}
      <!-- Esc closes the panel; a touch screen has no Esc key to press. -->
      {#if hasPointer()}<span aria-hidden="true"><Kbd keys="esc" variant="outline" /></span>{/if}
    {/snippet}
    {@render details()}
  </SidePanel>
{/if}

<ConfirmDialog
  bind:open={confirming}
  title="Delete {habit.name}?"
  description="Its check-ins go with it."
  confirm="Delete habit"
  onconfirm={remove}
/>

<style>
  /* All of it scrolls as one under the bar, as a task's page does. */
  .habit-page {
    position: absolute;
    /* Keep clear of the notch, status bar and home bar on iPad and iPhone. */
    inset: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) 0;
    overflow-y: auto;
    outline: none;
  }

  /* The reading width of a task's page. */
  .column {
    max-width: 680px;
    margin: 0 auto;
  }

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
    color: var(--mica-primary);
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
