<script lang="ts">
  // Habits in the space: a ring to tick today and the streak. A habit's
  // panel has its year, to fill in a day that was missed. New habit adds one.
  import {
    Button,
    ColumnRow,
    DayStrip,
    Dialog,
    EmptyState,
    HistoryStrip,
    Icon,
    IconChip,
    iconPath,
    ListColumns,
    ListGroup,
    ListRow,
    PageHeader,
    ProgressRing,
    Select,
    TextField,
    ToggleButton,
    ToggleGroup,
    media,
    type ListColumn,
  } from 'mica';
  import { MediaQuery } from 'svelte/reactivity';
  import { createHabit } from '../lib/actions';
  import {
    COLOR_OPTIONS,
    HABIT_ICONS,
    OFTEN_OPTIONS,
    checkIn,
    dayMark,
    dayName,
    habitHue,
    habitOn,
    nextHue,
    scheduleText,
    stripMarks,
    tap,
  } from '../lib/habits';
  import type { Screen } from '../lib/screen.svelte';
  import type { Stats } from '../lib/habits';
  import type { Habit, Schedule } from '../lib/types';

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
  /** The new habit's look: the least used hue to start, and no icon. */
  let color = $state('blue');
  let icon = $state('');
  $effect(() => {
    if (adding) color = nextHue(replica.habits.values());
  });
  const ICON_ITEMS = HABIT_ICONS.map((i) => ({ value: i, label: i[0]!.toUpperCase() + i.slice(1), icon: i }));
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
    if (createHabit(replica, addTo, name, s, Number(target), screen.day, screen.habits, { color, icon })) {
      name = '';
      icon = '';
      often = 'day';
      target = '1';
      adding = false;
    }
  }

  function toggleDay(d: number) {
    days = days.includes(d) ? days.filter((x) => x !== d) : [...days, d];
  }

  const streak = (n: number, unit: string) => (n ? `${n} ${unit}${n === 1 ? '' : 's'}` : 'No streak');
  /** The habit's icon if mica has it; otherwise its chip shows the first letter. */
  const iconOf = (h: Habit) => (h.icon && iconPath(h.icon) ? h.icon : undefined);

  /** The day the rings tick: today, or a day picked on the strip. */
  let picked = $state<string | undefined>();
  const day = $derived(picked && picked <= screen.day ? picked : screen.day);
  const isToday = $derived(day === screen.day);
  const dayWord = $derived(
    isToday ? 'today' : new Date(`${day}T12:00`).toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' }),
  );
  const on = (h: Habit) => (isToday ? screen.habitStats.get(h.id)?.today : habitOn(replica, h, day));

  /** Wide screens line the habits up in columns, with each one's last weeks drawn out. */
  const wide = new MediaQuery(media('xl'));
  const columns = $derived(wide.current && !phone);
  const habitColumns: ListColumn[] = $derived([
    { id: 'icon', width: '28px' },
    { id: 'name', label: 'Habit', width: 'minmax(160px, 1fr)', main: true },
    { id: 'history', head: months, width: 'minmax(0, 2fr)', hideBelow: 680 },
    { id: 'streak', label: 'Streak', width: '104px' },
    { id: 'rate', label: '30 days', width: '64px', align: 'end', hideBelow: 560 },
    { id: 'today', label: isToday ? 'Today' : dayWord, width: '80px', align: 'center' },
  ]);

  // A tap ticks; holding the ring (or Shift+Enter) skips the day, or takes the skip back.
  function skip(h: Habit) {
    checkIn(replica, h, day, { skipped: !on(h)?.skipped });
  }
</script>

{#snippet newHabit()}
  <Button variant="primary" onclick={() => (adding = true)}>New habit</Button>
{/snippet}

{#snippet chip(h: Habit)}
  <IconChip icon={iconOf(h)} color={habitHue(h)} size={phone ? 'md' : 'sm'}>
    {#if !iconOf(h)}{h.name.trim().slice(0, 1).toUpperCase()}{/if}
  </IconChip>
{/snippet}

{#snippet streakOf(st: Stats | undefined)}
  {#if st?.current}
    <span class="streak on"><Icon name="flame" size="sm" />{streak(st.current, st.unit)}</span>
  {:else}
    <span class="streak">No streak</span>
  {/if}
{/snippet}

<!-- What the row's second line says: the streak (when it has no column of its own), the count, the skip, the week. -->
{#snippet about(h: Habit, st: Stats | undefined, t: Stats['today'] | undefined, withStreak: boolean)}
  {#if withStreak && st?.current}
    {@render streakOf(st)}
  {:else}
    <span class="streak">{scheduleText(h)}</span>
  {/if}
  {#if h.target > 1}· {t?.count ?? 0} of {h.target} {dayWord}{/if}
  {#if t?.skipped}· skipped {dayWord}{/if}
  {#if 'per_week' in h.schedule}· {st?.weekDone ?? 0} of {h.schedule.per_week} this week{/if}
  {#if screen.space === 'all'}· {screen.spaces.find((s) => s.id === h.space_id)?.name ?? ''}{/if}
{/snippet}

{#snippet ring(h: Habit, t: Stats['today'] | undefined, size: number)}
  <ProgressRing
    class="ring"
    value={t?.count ?? 0}
    max={h.target}
    color={habitHue(h)}
    {size}
    doneStyle="tick"
    toggle={h.target === 1}
    label="{h.name}: {t?.done ? `done ${dayWord}` : t?.skipped ? `skipped ${dayWord}` : `tick for ${dayWord}`}"
    longPressLabel={t?.skipped ? 'Take back the skip' : `Skip ${dayWord}`}
    onpress={() => tap(replica, h, day)}
    onlongpress={() => skip(h)}
  >
    {#if t?.skipped}
      <Icon name="minus" size={16} />
    {:else if !t?.done && h.target > 1 && (t?.count ?? 0) > 0}
      {t?.count}
    {/if}
  </ProgressRing>
{/snippet}

<!-- Month names over the history column, as wide as the strips under them. -->
{#snippet months()}
  <HistoryStrip label="Months" day={() => null} today={screen.day} show="months" />
{/snippet}

<main class="habits" class:phone>
  <PageHeader title="Habits" breadcrumb={[{ label: screen.spaceName }]}>
    {#snippet actions()}
      <!-- The phone's New button, by the tab bar, already adds one. -->
      {#if screen.spaces.length && !phone}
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
      <div class="field">
        <label class="label" for="{formId}-color">Color</label>
        <div class="look">
          <IconChip icon={icon || undefined} color={color} size="sm">
            {#if !icon}{name.trim().slice(0, 1).toUpperCase()}{/if}
          </IconChip>
          <Select id="{formId}-color" label="Color" options={COLOR_OPTIONS} bind:value={color} />
        </div>
      </div>
      <div class="field">
        <span class="label" aria-hidden="true">Icon</span>
        <ToggleGroup label="Icon" items={ICON_ITEMS} iconOnly size="sm" bind:value={icon} />
      </div>
    </form>
    {#snippet footer()}
      <Button onclick={() => (adding = false)}>Cancel</Button>
      <Button variant="primary" type="submit" form={formId} disabled={!name.trim() || !schedule()}>Create habit</Button>
    {/snippet}
  </Dialog>

  {#if screen.habits.length}
    <DayStrip
      class="strip"
      label="Day"
      weekStart={screen.weekStart}
      bind:value={picked}
      today={screen.day}
      marks={(d) => stripMarks(replica, screen.habits, d)}
    />
    {#if columns}
      <ListColumns columns={habitColumns} class="columns">
        <ul class="rows wide">
          {#each screen.habits as h (h.id)}
            {@const st = screen.habitStats.get(h.id)}
            {@const t = on(h)}
            <ColumnRow
              current={screen.ui.habit === h.id}
              muted={!!t && !t.due && !t.done}
              onclick={() => (screen.ui.habit = h.id)}
            >
              {#snippet cell(column)}
                {#if column.id === 'icon'}
                  {@render chip(h)}
                {:else if column.id === 'name'}
                  {h.name}
                {:else if column.id === 'history'}
                  <HistoryStrip
                    label="{h.name}, the last weeks"
                    day={(d) => dayMark(replica, h, d)}
                    describeDay={(d) => dayName(replica, h, d.date, d.level)}
                    today={screen.day}
                    color={habitHue(h)}
                  />
                {:else if column.id === 'streak'}
                  {@render streakOf(st)}
                {:else if column.id === 'rate'}
                  <span class="rate">{st?.rate == null ? '–' : `${Math.round(st.rate * 100)}%`}</span>
                {:else}
                  {@render ring(h, t, 32)}
                {/if}
              {/snippet}
              {#snippet description()}{@render about(h, st, t, false)}{/snippet}
            </ColumnRow>
          {/each}
        </ul>
      </ListColumns>
    {:else}
      <ul class="rows">
        {#each screen.habits as h (h.id)}
          {@const st = screen.habitStats.get(h.id)}
          {@const t = on(h)}
          <ListRow
            class="habit"
            size="md"
            current={screen.ui.habit === h.id}
            muted={!!t && !t.due && !t.done}
            onclick={() => (screen.ui.habit = h.id)}
          >
            {#snippet leading()}{@render chip(h)}{/snippet}
            {h.name}
            {#snippet description()}{@render about(h, st, t, true)}{/snippet}
            {#snippet end()}{@render ring(h, t, phone ? 44 : 36)}{/snippet}
          </ListRow>
        {/each}
      </ul>
    {/if}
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
        <ListRow muted selected={screen.ui.habit === h.id} onclick={() => (screen.ui.habit = h.id)}>{h.name}</ListRow>
      {/each}
    </ListGroup>
  {/if}
  {#if screen.habits.length}
    <p class="hint">
      {phone ? 'Tap a ring to tick the day, hold it to skip.' : 'Click a ring to tick the day, right-click to skip.'} Pick a day above to fill one in.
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
    position: relative;
    overflow-y: auto;
    padding-bottom: var(--page-end, 0);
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
    font: var(--mica-type-label-large);
    letter-spacing: var(--mica-tracking-label-large);
    font-size: var(--mica-font-size-sm);
    color: var(--mica-on-surface-variant);
  }

  .look {
    display: flex;
    align-items: center;
    gap: var(--mica-space-2);
  }

  .days {
    display: flex;
    flex-wrap: wrap;
    gap: var(--mica-space-1);
  }

  .habits :global(.strip) {
    padding: 0 var(--mica-space-4) var(--mica-space-2);
  }

  /* The lists' edges line up with the page's title. */
  .habits :global(.columns),
  .habits > :global(.mica-list-group) {
    margin: 0 var(--mica-space-4);
  }

  .rows {
    list-style: none;
    padding: 0 var(--mica-space-4) var(--mica-space-2);
  }

  .rows.wide {
    padding: 0;
  }

  .rate {
    font-variant-numeric: tabular-nums;
    color: var(--mica-on-surface-variant);
  }

  /* Room at the end of the page, as Today has, after the help line rather than between it and the habits. */
  .phone {
    padding-bottom: var(--mica-space-6);
  }

  .streak {
    font-variant-numeric: tabular-nums;
  }

  .streak.on {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    color: var(--mica-label-orange-text);
  }

  .hint {
    padding: var(--mica-space-2) var(--mica-space-4) var(--mica-space-3);
    font: var(--mica-type-body-small);
    letter-spacing: var(--mica-tracking-body-small);
    color: var(--mica-on-surface-variant);
  }
</style>
